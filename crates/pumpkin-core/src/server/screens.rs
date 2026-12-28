//! Large pictures made of maps in item frames, which only exist on the players' clients.
//!
//! Compared to real item frames, they cost nothing while nobody is around, are sent nearest
//! first and spread over many ticks, can be seen across the whole view distance, and can
//! change while players look at them.
//!
//! The layout file has one line per screen: `x y z facing width height seconds picture...`.
//! The position is the frame at the top left as seen from the front, and `facing` is 2 for
//! north, 3 for south, 4 for west and 5 for east. A screen with several pictures shows each
//! of them for that many seconds. A picture is a file with the map colors of one 128x128
//! tile after another, row by row.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use bytes::Bytes;
use pumpkin_config::screens::ScreensConfig;
use pumpkin_data::data_component::DataComponent;
use pumpkin_data::data_component_impl::{DataComponentImpl, MapIdImpl};
use pumpkin_data::entity::EntityType;
use pumpkin_data::item::Item;
use pumpkin_data::item_stack::ItemStack;
use pumpkin_data::packet::CURRENT_MC_VERSION;
use pumpkin_data::tracked_data::item_frame;
use pumpkin_protocol::codec::item_stack_seralizer::ItemStackSerializer;
use pumpkin_protocol::codec::var_int::VarInt;
use pumpkin_protocol::java::client::play::{
    CMapItemData, CRemoveEntities, CSetEntityMetadata, CSpawnEntity, MapPatch, Metadata,
};
use pumpkin_util::math::vector3::Vector3;
use rustc_hash::{FxHashMap, FxHashSet};
use tracing::warn;
use uuid::Uuid;

use super::Server;
use crate::entity::EntityBase;
use crate::net::ClientPlatform;
use crate::net::java::JavaClient;

const MAP_SIZE: u8 = 128;
const TILE_BYTES: usize = MAP_SIZE as usize * MAP_SIZE as usize;
/// Far above the numbers that the server hands out by itself.
const FIRST_ENTITY_ID: i32 = 1_500_000_000;
const FIRST_MAP_ID: i32 = 1_000_000;
const SHARED_FLAG_INVISIBLE: i8 = 0x20;

const TICKS_PER_REFRESH: u32 = 20;
/// What each player gets per tick. A tile counts as [`TILE_COST`].
const BUDGET: u32 = 24;
const TILE_COST: u32 = 3;
/// Players who still wait for this many steps do not get picture changes on top.
const MAX_BACKLOG: usize = 500;
/// Nothing is added while a slow connection still has this much to send.
const MAX_UNSENT_BYTES: usize = 512 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Place {
    top_left: [i32; 3],
    facing: u8,
    width: u16,
    height: u16,
}

impl Place {
    fn frames(self) -> i32 {
        i32::from(self.width) * i32::from(self.height)
    }

    /// The block a frame hangs in, counting from the top left, row by row.
    fn frame(self, index: i32) -> Vector3<f64> {
        let width = i32::from(self.width);
        let (column, row) = (index % width, index / width);
        let [x, y, z] = self.top_left;
        let (x, z) = match self.facing {
            2 => (x - column, z),
            3 => (x + column, z),
            4 => (x, z + column),
            _ => (x, z - column),
        };
        Vector3::new(f64::from(x), f64::from(y - row), f64::from(z))
    }

    fn squared_distance(self, position: Vector3<f64>) -> f64 {
        let [x, y, z] = self.top_left.map(f64::from);
        (Vector3::new(x, y, z) - position).length_squared()
    }
}

struct Picture {
    first_map: i32,
    /// One ready-made map packet per frame, shared by all players.
    tiles: Vec<Bytes>,
}

struct Screen {
    place: Place,
    first_entity: i32,
    seconds: u64,
    pictures: Vec<Arc<Picture>>,
}

impl Screen {
    const fn picture_at(&self, now: Duration) -> usize {
        (now.as_secs() / self.seconds) as usize % self.pictures.len()
    }
}

#[derive(Default)]
struct Layout {
    text: String,
    screens: Vec<Arc<Screen>>,
}

/// Turns the files into a [`Layout`]. Lives outside the tick because it reads from the disk.
struct Loader {
    entities: FxHashMap<Place, i32>,
    pictures: FxHashMap<String, Arc<Picture>>,
    next_entity: i32,
    next_map: i32,
}

impl Loader {
    fn load(&mut self, text: String, folder: &Path) -> Layout {
        let mut screens = Vec::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            if let Some(screen) = self.screen(line, folder) {
                screens.push(Arc::new(screen));
            } else {
                warn!("Skipped a screen that is not valid: {line}");
            }
        }
        self.pictures
            .retain(|_, picture| Arc::strong_count(picture) > 1);
        Layout { text, screens }
    }

    fn screen(&mut self, line: &str, folder: &Path) -> Option<Screen> {
        let mut words = line.split_whitespace();
        let mut number = || words.next()?.parse::<i32>().ok();
        let top_left = [number()?, number()?, number()?];
        let facing = u8::try_from(number()?)
            .ok()
            .filter(|facing| (2..=5).contains(facing))?;
        let mut size = || u16::try_from(number()?).ok().filter(|size| *size > 0);
        let (width, height) = (size()?, size()?);
        let seconds = u64::try_from(number()?).ok()?.max(1);
        let place = Place {
            top_left,
            facing,
            width,
            height,
        };
        let pictures = words
            .map(|name| self.picture(name, place.frames(), folder))
            .collect::<Option<Vec<_>>>()
            .filter(|pictures| !pictures.is_empty())?;
        let next_entity = &mut self.next_entity;
        let first_entity = *self.entities.entry(place).or_insert_with(|| {
            let first = *next_entity;
            *next_entity += place.frames();
            first
        });
        Some(Screen {
            place,
            first_entity,
            seconds,
            pictures,
        })
    }

    fn picture(&mut self, name: &str, frames: i32, folder: &Path) -> Option<Arc<Picture>> {
        if let Some(picture) = self.pictures.get(name) {
            return (picture.tiles.len() == frames as usize).then(|| picture.clone());
        }
        // Names, not paths: a layout cannot reach other folders.
        if name.contains(['/', '\\', ':']) || name.contains("..") {
            return None;
        }
        let colors = std::fs::read(folder.join(name)).ok()?;
        if colors.len() != frames as usize * TILE_BYTES {
            return None;
        }
        let first_map = self.next_map;
        let tiles = colors
            .as_chunks::<TILE_BYTES>()
            .0
            .iter()
            .zip(first_map..)
            .map(|(data, map_id)| {
                let patch = MapPatch {
                    columns: MAP_SIZE,
                    rows: MAP_SIZE,
                    x: 0,
                    z: 0,
                    data,
                };
                let packet = CMapItemData::new(VarInt(map_id), 0, false, true, None, Some(patch));
                JavaClient::serialize_packet_for_version(&packet, CURRENT_MC_VERSION).ok()
            })
            .collect::<Option<Vec<_>>>()?;
        self.next_map += frames;
        let picture = Arc::new(Picture { first_map, tiles });
        self.pictures.insert(name.to_owned(), picture.clone());
        Some(picture)
    }
}

enum Step {
    Remove(Arc<Screen>),
    Tile(Arc<Picture>, usize),
    Hang(Arc<Screen>, i32),
    Show(Arc<Screen>, i32, i32),
}

struct Viewer {
    entity_id: i32,
    layout: Arc<Layout>,
    /// Which picture each screen of the layout shows.
    showing: Vec<usize>,
    /// The pictures this client has, by their first map.
    known: FxHashSet<i32>,
    queue: VecDeque<Step>,
}

impl Viewer {
    fn new(entity_id: i32) -> Self {
        Self {
            entity_id,
            layout: Arc::default(),
            showing: Vec::new(),
            known: FxHashSet::default(),
            queue: VecDeque::new(),
        }
    }

    fn need(&mut self, picture: &Arc<Picture>) {
        if self.known.insert(picture.first_map) {
            self.queue
                .extend((0..picture.tiles.len()).map(|i| Step::Tile(picture.clone(), i)));
        }
    }

    fn show(&mut self, screen: &Arc<Screen>, picture: usize) {
        let picture = &screen.pictures[picture];
        self.need(picture);
        let first_map = picture.first_map;
        self.queue.extend(
            (0..screen.place.frames()).map(|i| Step::Show(screen.clone(), i, first_map + i)),
        );
    }

    /// Queues whatever turns the screens this player sees into `layout`.
    fn update(&mut self, layout: &Arc<Layout>, position: Vector3<f64>, now: Duration) {
        let old = std::mem::replace(&mut self.layout, layout.clone());
        let old_showing = std::mem::take(&mut self.showing);
        let shown_before: FxHashMap<Place, i32> = old
            .screens
            .iter()
            .zip(old_showing)
            .map(|(screen, shown)| (screen.place, screen.pictures[shown].first_map))
            .collect();
        let places: FxHashSet<Place> = layout.screens.iter().map(|s| s.place).collect();
        for screen in old.screens.iter().filter(|s| !places.contains(&s.place)) {
            self.queue.push_back(Step::Remove(screen.clone()));
        }
        self.showing = layout.screens.iter().map(|s| s.picture_at(now)).collect();

        // Nearest first, so that what the player looks at appears at once.
        let mut order: Vec<usize> = (0..layout.screens.len()).collect();
        order.sort_by(|a, b| {
            let distance = |i: usize| layout.screens[i].place.squared_distance(position);
            distance(*a).total_cmp(&distance(*b))
        });
        for &i in &order {
            let screen = &layout.screens[i];
            let picture = self.showing[i];
            match shown_before.get(&screen.place) {
                Some(first_map) if *first_map == screen.pictures[picture].first_map => {}
                Some(_) => self.show(screen, picture),
                None => {
                    self.need(&screen.pictures[picture]);
                    self.queue
                        .extend((0..screen.place.frames()).map(|f| Step::Hang(screen.clone(), f)));
                    self.show(screen, picture);
                }
            }
        }
        // Then the pictures that come up later.
        for &i in &order {
            for picture in &layout.screens[i].pictures {
                self.need(picture);
            }
        }
    }

    fn turn_pages(&mut self, now: Duration) {
        if self.queue.len() > MAX_BACKLOG {
            return;
        }
        let layout = self.layout.clone();
        for (i, screen) in layout.screens.iter().enumerate() {
            let next = screen.picture_at(now);
            if self.showing[i] != next {
                self.showing[i] = next;
                self.show(screen, next);
            }
        }
    }

    fn send(&mut self, client: &JavaClient) {
        let mut budget = BUDGET;
        while client.pending_bytes.load(Ordering::Relaxed) < MAX_UNSENT_BYTES
            && let Some(step) = self.queue.front()
        {
            let cost = if matches!(step, Step::Tile(..)) {
                TILE_COST
            } else {
                1
            };
            if budget < cost {
                return;
            }
            budget -= cost;
            if let Some(packet) = step.packet(client) {
                client.try_enqueue_packet_data_unobserved(packet);
            }
            self.queue.pop_front();
        }
    }
}

impl Step {
    fn packet(&self, client: &JavaClient) -> Option<Bytes> {
        match self {
            Self::Remove(screen) => {
                let ids: Vec<VarInt> = (0..screen.place.frames())
                    .map(|i| VarInt(screen.first_entity + i))
                    .collect();
                client.serialize_packet(&CRemoveEntities::new(&ids)).ok()
            }
            Self::Tile(picture, index) => Some(picture.tiles[*index].clone()),
            Self::Hang(screen, index) => {
                let entity_id = screen.first_entity + index;
                client
                    .serialize_packet(&CSpawnEntity::new(
                        VarInt(entity_id),
                        Uuid::from_u128(entity_id as u128),
                        VarInt(i32::from(EntityType::GLOW_ITEM_FRAME.id)),
                        screen.place.frame(*index),
                        0.0,
                        0.0,
                        0.0,
                        VarInt(i32::from(screen.place.facing)),
                        Vector3::new(0.0, 0.0, 0.0),
                    ))
                    .ok()
            }
            Self::Show(screen, index, map_id) => {
                let map = ItemStack::new_with_component(
                    1,
                    &Item::FILLED_MAP,
                    vec![(
                        DataComponent::MapId,
                        Some(MapIdImpl { id: *map_id }.to_dyn()),
                    )],
                );
                let mut data = Vec::new();
                // Hides the frame but not the map in it.
                Metadata::new(item_frame::SHARED_FLAGS, SHARED_FLAG_INVISIBLE)
                    .write(&mut data, &CURRENT_MC_VERSION)
                    .ok()?;
                Metadata::new(item_frame::ITEM, ItemStackSerializer::from(map))
                    .write(&mut data, &CURRENT_MC_VERSION)
                    .ok()?;
                data.push(255);
                let entity_id = VarInt(screen.first_entity + index);
                client
                    .serialize_packet(&CSetEntityMetadata::new(entity_id, data.into()))
                    .ok()
            }
        }
    }
}

pub struct Screens {
    started: Instant,
    ticks: AtomicU32,
    layout: Arc<ArcSwap<Layout>>,
    loader: Arc<Mutex<Loader>>,
    loading: Arc<AtomicBool>,
    viewers: Mutex<FxHashMap<Uuid, Viewer>>,
}

impl Default for Screens {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            ticks: AtomicU32::new(0),
            layout: Arc::default(),
            loader: Arc::new(Mutex::new(Loader {
                entities: FxHashMap::default(),
                pictures: FxHashMap::default(),
                next_entity: FIRST_ENTITY_ID,
                next_map: FIRST_MAP_ID,
            })),
            loading: Arc::default(),
            viewers: Mutex::default(),
        }
    }
}

impl Screens {
    pub fn tick(&self, server: &Server) {
        let config = &server.advanced_config.screens;
        if config.layout.is_none() {
            return;
        }
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed);
        if tick.is_multiple_of(TICKS_PER_REFRESH) {
            self.refresh(server, config);
        }

        let now = self.started.elapsed();
        let layout = self.layout.load_full();
        let mut viewers = self.viewers.lock().unwrap_or_else(PoisonError::into_inner);
        let worlds = server.worlds.load();
        let Some(world) = worlds.first() else { return };
        let players = world.players.load();
        viewers.retain(|id, _| players.iter().any(|player| player.gameprofile.id == *id));
        for player in players.iter() {
            let ClientPlatform::Java(client) = player.client.as_ref() else {
                continue;
            };
            if !player.has_client_loaded() {
                continue;
            }
            let entity = player.get_entity();
            let viewer = viewers
                .entry(player.gameprofile.id)
                .or_insert_with(|| Viewer::new(entity.entity_id));
            // The same account, but a new connection.
            if viewer.entity_id != entity.entity_id {
                *viewer = Viewer::new(entity.entity_id);
            }
            if !Arc::ptr_eq(&viewer.layout, &layout) {
                viewer.update(&layout, entity.pos.load(), now);
            }
            viewer.turn_pages(now);
            viewer.send(client);
        }
    }

    /// Picks up changes to the layout file, without holding up the tick.
    fn refresh(&self, server: &Server, config: &ScreensConfig) {
        let Some(path) = config.layout.clone() else {
            return;
        };
        if self.loading.swap(true, Ordering::AcqRel) {
            return;
        }
        let folder = config.pictures.clone();
        let (layout, loader, loading) = (
            self.layout.clone(),
            self.loader.clone(),
            self.loading.clone(),
        );
        server.runtime.spawn_blocking(move || {
            // A file that is not there means no screens.
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if layout.load().text != text {
                let mut loader = loader.lock().unwrap_or_else(PoisonError::into_inner);
                layout.store(Arc::new(loader.load(text, &folder)));
            }
            loading.store(false, Ordering::Release);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loader() -> Loader {
        Loader {
            entities: FxHashMap::default(),
            pictures: FxHashMap::default(),
            next_entity: FIRST_ENTITY_ID,
            next_map: FIRST_MAP_ID,
        }
    }

    #[test]
    fn frames_run_from_the_top_left_as_seen_from_the_front() {
        let place = |facing| Place {
            top_left: [10, 60, 20],
            facing,
            width: 2,
            height: 2,
        };
        // The last frame is one to the viewer's right and one down.
        assert_eq!(place(2).frame(3), Vector3::new(9.0, 59.0, 20.0));
        assert_eq!(place(3).frame(3), Vector3::new(11.0, 59.0, 20.0));
        assert_eq!(place(4).frame(3), Vector3::new(10.0, 59.0, 21.0));
        assert_eq!(place(5).frame(3), Vector3::new(10.0, 59.0, 19.0));
    }

    #[test]
    fn skips_lines_that_are_not_valid_and_keeps_the_rest() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        std::fs::write(folder.path().join("good"), vec![7; 2 * TILE_BYTES])?;
        let text = "0 0 0 3 2 1 5 good\n\
                    0 0 0 3 3 1 5 good\n\
                    0 0 0 9 2 1 5 good\n\
                    0 0 0 3 2 1 5 missing\n\
                    0 0 0 3 2 1 5 ../good\n\
                    0 0 0 3 2 1 5\n\
                    nonsense";
        let layout = loader().load(text.into(), folder.path());
        assert_eq!(layout.screens.len(), 1);
        assert_eq!(layout.screens[0].pictures[0].tiles.len(), 2);
        Ok(())
    }

    #[test]
    fn only_changed_screens_are_sent_again() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        for name in ["a", "b", "c"] {
            std::fs::write(folder.path().join(name), vec![1; TILE_BYTES])?;
        }
        let mut loader = loader();
        let first = Arc::new(loader.load("0 0 0 3 1 1 5 a\n9 0 0 3 1 1 5 b".into(), folder.path()));
        let second =
            Arc::new(loader.load("0 0 0 3 1 1 5 a\n9 0 0 3 1 1 5 c".into(), folder.path()));
        let mut viewer = Viewer::new(1);
        let origin = Vector3::new(0.0, 0.0, 0.0);
        viewer.update(&first, origin, Duration::ZERO);
        // A tile, a frame and what it shows, for both.
        assert_eq!(viewer.queue.len(), 6);
        viewer.queue.clear();
        viewer.update(&second, origin, Duration::ZERO);
        assert_eq!(viewer.queue.len(), 2);
        assert!(matches!(viewer.queue[0], Step::Tile(..)));
        assert!(matches!(viewer.queue[1], Step::Show(..)));
        viewer.queue.clear();
        viewer.update(&Arc::default(), origin, Duration::ZERO);
        assert!(
            viewer
                .queue
                .iter()
                .all(|step| matches!(step, Step::Remove(_)))
        );
        assert_eq!(viewer.queue.len(), 2);
        Ok(())
    }
}
