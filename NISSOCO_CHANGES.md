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
| Advancements can be turned off | None in the lobbies | `e90a6e48` (#4410) | after 0.2.2 | not compiled yet |
| Plugin sounds play the right sound | Menu sounds | `6cabc018` (#4160) | after 0.2.2 | not compiled yet |
| No kick for a second teleport | `/spawn`, falling into the void | `2e5b41fc` (#3466) | after 0.2.2 | not compiled yet |
| Coloured item descriptions are kept | Hotbar items | `2705f7e9` (#4688) | after 0.2.2 | not compiled yet |
| Coloured item names are kept | Hotbar items | `968a7f6b` (#4687) | after 0.2.2 | not compiled yet |

## Changes not in Pumpkin yet

**Carry these over to every new version**, unless the pull request was merged by then.

| Change | Why the lobbies need it | Where it comes from | State |
|---|---|---|---|
| `hide_player` and `show_player` really hide and show players | Player visibility item | Open pull request #4731 by Wiktor Józwiak (`fb846bd0`, `48542146`). Left out: an unrelated transfer test that came along when resolving the conflict. The second commit was adapted by hand to our older tracker | not compiled yet |

## Still to do

| Change | Why the lobbies need it | Plan |
|---|---|---|
| Pictures for maps in item frames | Banners; the proxy draws them now | Adapt `b743a420` (#5089), which does not apply as it is. Check that changing pictures reach every player |
| Closing a menu from a plugin | Lobby menu | Newer Pumpkin has `close-inventory` in its plugin API. `Player::close_handled_screen` already exists here |
| Held item of players shown again | Player visibility item | Should work through `add_pairing` once hiding works. Check it |

## Moving to a new Pumpkin version

1. `git fetch upstream --tags`
2. Start a branch from the new version's tag.
3. Go through "Changes not in Pumpkin yet". Check whether each one is in the new version. If not, `git cherry-pick -x` our commit.
4. Update "Based on" and empty the first table.
5. Build it, run the lobby tests, and only then switch the lobbies over.
