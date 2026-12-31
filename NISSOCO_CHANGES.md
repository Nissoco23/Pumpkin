# Our changes to Pumpkin

This is the Nissoco Network's fork of [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin). It runs the lobbies.
This file lists every difference from the original, so that we know what to carry over to a new version.

- **Based on:** Pumpkin `0.2.2+26.3-26.60` (Minecraft 26.3), commit `eda69440`
- **Our branch:** `nissoco`
- **Why not the newest version:** Pumpkin 0.3 is for Minecraft 26.4, and our proxy (Infrarust 2.0.0-beta.5) supports up to 26.3.

To see the real difference at any time: `git log --oneline 0.2.2+26.3-26.60..nissoco`

## Rules for this file

1. Every change to Pumpkin's code gets a row here, in the same commit or the one right after it.
2. A change that comes from Pumpkin itself is taken with `git cherry-pick -x`, so its author and original commit stay recorded.
3. Keep changes small and separate. One feature or fix per commit.

## Changes taken from Pumpkin's own newer code

These disappear by themselves when we move to a version that has them. Do not carry them over.

| Change | Why the lobbies need it | Original | In Pumpkin since | State |
|---|---|---|---|---|
| Advancements can be turned off | None in the lobbies | `e90a6e48` (#4410) | after 0.2.2 | tested |
| Plugin sounds play the right sound | Menu sounds | `6cabc018` (#4160) | after 0.2.2 | tested |
| No kick for a second teleport | `/spawn`, falling into the void | `2e5b41fc` (#3466) | after 0.2.2 | tested |
| Coloured item descriptions are kept | Hotbar items | `2705f7e9` (#4688) | after 0.2.2 | tested |
| Coloured item names are kept | Hotbar items | `968a7f6b` (#4687) | after 0.2.2 | tested |

## Changes not in Pumpkin yet

**Carry these over to every new version**, unless the pull request was merged by then.

| Change | Why the lobbies need it | Where it comes from | State |
|---|---|---|---|
| `hide_player` and `show_player` really hide and show players | Player visibility item | Open pull request #4731 by Wiktor Józwiak (`fb846bd0`, `48542146`). Left out: an unrelated transfer test that came along when resolving the conflict. The second commit was adapted by hand to our older tracker | tested |
| `[screens]` in `pumpkin.toml`: banners made of pictures that only exist on the players' screens | Banners | Ours: `pumpkin-config/src/screens.rs`, `pumpkin-core/src/server/screens.rs`, and three lines in `server/mod.rs`. Replaces what our proxy did. Pumpkin's own fix for maps in item frames (`b743a420`, #5089) is not needed with it | tested |
| `Player::set_hides_players`, and `set-hides-players` for plugins: hides everyone, also who joins later | Player visibility item | Ours, on top of #4731: `entity/player.rs`, `v0.1/player.wit`, `pumpkin-wasm-host-v0_1/src/player.rs` | tested |
| `close-inventory` for plugins using the 0.1 interface | Lobby menu | Ours; copies the function of that name in the 0.2 interface: `v0.1/player.wit`, `bindings.rs` and `player.rs` in `pumpkin-wasm-host-v0_1` | tested |
| Joining: the tab list goes out right after login, and only after the teleport do the newcomer and the others see each other, through the entity tracker | Without it, a player who hides the others still sees everyone who joins later, and players who join at the same moment can miss each other | Ours, in the order of Pumpkin 0.3: `world/mod.rs` (`add_player` and the two spawn functions). **Drop it** when moving to 0.3 or newer | tested |
| The item in a player's hand is sent when they come into view | Without it, players shown again have empty hands | Ours: `add_pairing` in `world/entity_tracker.rs`. Pumpkin's newest code (December 2026) seems to need it too, so it is a candidate for a pull request | tested |
| `only_granted` in `[commands]` of `pumpkin.toml`: players without a permission level only have the commands they were given one by one, also when a command is for everyone by default | Players do not see how the server runs, and new commands stay hidden by themselves | Ours: `pumpkin-config/src/commands.rs`, `pumpkin-util/src/permission.rs`, `server/mod.rs` | tested |
| The command list sent to a player only has what that player can use | Without it, the names of all commands are in the packet, for anyone who looks inside it | Ours: `command/client_suggestions.rs`. Vanilla does the same, so it is a candidate for a pull request | tested |
| Suggestions leave out what the player cannot use | The same | Ours: `get_completion_suggestions` in `pumpkin-command/src/node/dispatcher.rs` | tested |
| `brand` in `pumpkin.toml`: the name of the software on the F3 screen | It says "Rust" | Ours: `pumpkin-config/src/lib.rs`, `server/connection_cache.rs`, `server/mod.rs`. The default is still "Pumpkin" | tested |
| Hitting an entity that the server does not know fires `PlayerInteractUnknownEntityEvent`, also for 26.1 and newer, and with PvP off | NPCs that only exist on the players' screens can be left-clicked | Ours: `net/java/play/attack.rs`. Newer games send hits as a packet of their own, which missed the event, so it is a candidate for a pull request | tested |
| Plugins can suggest words for a command without crashing the server | `/friend` suggests names. Without it, the first player to press Tab there takes the whole lobby down | Two lines in each `commands/executor.rs` of `pumpkin-wasm-host-v0_1` and `-v0_2`, as in Pumpkin's newest code (December 2026): these run on a thread without a Tokio runtime. **Drop it** when moving to a version that has it | tested |
| Plugins can hide an item's tooltip, or parts of it, with the `TooltipDisplay` component | Pointing at the glass panes of the game menu shows nothing | The `TooltipDisplay` part of `fd3bb125` in Pumpkin's own newer code; the rest of that commit is far too large to take: `basic.rs` in `pumpkin-data`, `codec/data_component.rs` in `pumpkin-protocol`, and the default in `item.rs` of `pumpkin-codegen` and `pumpkin-data`. **Drop it** when moving to 0.3 or newer | tested |

## Moving to a new Pumpkin version

1. `git fetch upstream --tags`
2. Start a branch from the new version's tag.
3. Go through "Changes not in Pumpkin yet". Check whether each one is in the new version. If not, `git cherry-pick -x` our commit.
4. Update "Based on" and empty the first table.
5. Build it, run the lobby tests, and only then switch the lobbies over.
