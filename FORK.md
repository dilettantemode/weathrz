# Working on weathrz

weathrz is a rewrite in [Blood](https://blood-lang.org) of
[Veirt/weathr](https://github.com/Veirt/weathr), a Rust app (GPL-3.0-or-later, see
`LICENSE`). The [README](README.md) describes the app; this file covers how it relates to
weathr, building and testing it, adding a character to the sky, updating the holiday tables,
making a release, the known gaps and ideas for later.

## weathrz and weathr

weathrz began as a fork of weathr 1.4.0 (commit `7d403a0`, 12 August 2026). Versions 1.x
were that fork, in Rust. Version 2.0.0 is the same app written again in Blood, and this
repository starts there: its history holds none of weathr's commits, and nothing can be
merged from weathr. To follow a change there, read it in
[weathr's repository](https://github.com/Veirt/weathr/commits/main) and write it here by hand.

What is still weathr's: the design of the app and its scene, the choice of weather services
and how their answers are read, and the config file. The config folder is `weathrz`; until it
exists, weathrz reads weathr's, and `WEATHR_LATITUDE` and `WEATHR_LONGITUDE` keep their names.

The scene is drawn as version 1.1.1 drew it, cell for cell. `src/golden/` replays scenes that
were recorded from that version and compares a fingerprint of every frame (see "Build and
test"), and `src/app_frames_tests.blood` holds whole frames.

What is different from version 1.1.1:

- It needs the `curl` program: every request goes through it. The Rust version had its own
  TLS library.
- `--self-update` downloads the release archive, checks it against `SHA256SUMS` and replaces
  the binary. It used to build the release with cargo.
- It is built for Linux (x86-64) and macOS (Apple silicon, untested), not for Intel Macs or
  Windows.
- `--completions` knows bash, fish and zsh, no longer elvish or PowerShell.
- Without a Met Office key, `[provider.MetOffice]` ends the program with a message instead
  of a panic.
- Computed sunrise and sunset times are no longer a minute early at places east of UTC.
- The program ends when its terminal disappears.
- The messages for a wrong command line are worded differently; the exit codes are the same.

## Build and test

Blood 0.0.27 is pinned in `package.blood`; clang 16 or newer does the linking.

```bash
blood check                                   # types and ownership
blood lint                                    # blood-lint.json lists the rules that are off
blood test --release                          # the test suite, without the network
blood build weathrz.main --release -o weathrz # the program
blood run -- --simulate rain                  # build and run it, with its flags after --
```

Two files are generated, and CI fails when they are out of date:

```bash
blood run tools/embed.blood      # src/assets.blood, from the files in assets/
blood run tools/holidays.blood   # src/events/world.blood and the dates its tests check,
                                 # from the tables in docs/holidays/
```

Tests that need the network are skipped. The recorded scenes are kept as one fingerprint each
in `src/golden/pins.blood`, so a change to how something moves or looks fails the test of its
scenes. When the change is meant, its fingerprint has to change too; there is no tool for that
yet.

`blood run weathrz.manpage.main -- weathrz.1` writes the man page.

## Add your own character to the sky

Characters are built in: you add two text files and one entry in the code, then
rebuild. The example below adds a paper crane with the id `paper-crane`.

1. **Draw the art** in `assets/characters/paper-crane.txt`:

   ```text
   # Paper crane, drawn by <you>
    __/\
   <__  >==
      \/
   ---
       /\
   <__  >==
    ~~\/
   ```

   - The first line is a `#` comment with the name and the credit. Lines starting with `#`
     are skipped.
   - Draw it facing right, or facing left if you register it as `left` in step 3.
   - A line holding only `---` starts the next frame. Frames play in turn, one every
     0.3 s. One frame is fine; two give a flap, a blink or a wheel turn.
   - Give every frame the same number of lines, and pad with empty lines if needed.
     Columns line up across frames, because one shared indent is trimmed from all of
     them.
   - Keep it 9 lines tall or less. Width is free; the long dragon is 59 columns.
   - Use plain ASCII. Trailing spaces do not matter.

2. **Colour it** in `assets/characters/paper-crane.mask.txt`. The mask
   copies the art's shape: every non-space character in the art gets a letter, and every
   space stays a space, frame for frame and line for line.

   ```text
   # mask for paper-crane.txt
    ffff
   fff  fyy
      ff
   ---
       ff
   fff  fyy
    ccff
   ```

   Each letter picks a colour from the active theme:

   | Letter | Colour | Letter | Colour | Letter | Colour |
   |---|---|---|---|---|---|
   | `f` | foreground | `y` | yellow | `b` | blue |
   | `u` | muted | `g` | green | `B` | dark blue |
   | `s` | subtle | `G` | dark green | `m` | magenta |
   | `r` | red | `c` | cyan | `n` | brown |
   | `o` | orange | `t` | tan | `N` | dark brown |

   Then run `blood run tools/embed.blood`. It copies both files into `src/assets.blood` as
   `CHARACTERS_PAPER_CRANE` and `CHARACTERS_PAPER_CRANE_MASK`, because Blood cannot read a
   file into the program while compiling.

3. **Register it** at the end of `FLYERS` in `src/animation/flyers/catalogue.blood`, and add
   one to the count in its type (`[FlyerDef; 26]`):

   ```text
       FlyerDef {
           id: "paper-crane", credit: "drawn by <you>",
           right: weathrz.assets.CHARACTERS_PAPER_CRANE,
           mask: weathrz.assets.CHARACTERS_PAPER_CRANE_MASK,
           fill: FlyerFill.Mirror, pace: FlyerPace.Slow, hours: FlyerHours.Day,
           ink: FlyerInk.Mask, kind: FlyerKind.Character,
       },
   ```

   - `right` / `left`: the direction the art faces. Set exactly one of them.
   - `fill`: `Mirror` flips the art for the other direction. It only works when every
     character has a mirror image, such as `/` and `\`, `(` and `)`, `<` and `>`, `[` and
     `]`, `{` and `}`, or symmetric ones like `-`, `_`, `=`, `|`, `.`, `o`, `~`, `^`. Letters
     such as `S` or `F` cannot flip, so leave `fill` out (one direction only) for art with text.
     `Same` flies the same art both ways.
   - `pace`: `Slow`, `Normal` or `Fast`.
   - `hours`: `Any`, `Day`, `Night`, `CalmDay` (day, wind under 20 km/h) or `MoonNight`
     (night with the moon showing; it then rides along the moon's row).
   - Keep `ink: FlyerInk.Mask` and `kind: FlyerKind.Character`.

4. **Update the roster tests** in `src/animation/flyers/catalogue_tests.blood`:
   - in "characters fly their pinned directions", add `"paper-crane: both ways"` at the end
     (`right` or `left` for a one-way piece; `--list-flyers` shows which);
   - in "every flyer keeps its hours", add `"paper-crane: by day"`;
   - in "there are fifteen aircraft, two seasonal flyers and nine characters", change the `9`.

   Then update the `characters = []` comment in `README.md` with the new id.

5. **Test and preview:**

   ```bash
   blood test --release
   blood run -- --list-flyers
   blood run -- --simulate clear --flyer paper-crane
   ```

   The tests check the `#` header lines, that the mask matches the art cell for cell,
   that it uses known letters, the height limit, and that mirrored frames stay aligned.
   "the sky carries no borrowed names" also turns away the names of well-known film and
   comic characters: draw your own rather than someone else's. A new character changes whose
   turn it is, so the recorded flights in `src/golden/flyers_tests.blood` fail as well: the
   tests of the long flights, of each character and of flights without a moon.
   For night pieces, add `--night`, or `--date 2026-10-26T21:00` for a full moon.

6. **Install:** build it and move it to your PATH, as in the [README](README.md#from-source).

About one flight in 12 is a character. To see yours more often, or to pick which
characters fly, set this in `~/.config/weathrz/config.toml`:

```toml
[sky]
characters = ["paper-crane", "ufo"]   # empty = all of them
specials = 3                           # about one flight in 3 is a character
every = "busy"                         # a flight every 20-40 s
```

Aircraft work the same way, in the same list, without `ink` and `kind`. Their art lives in
`assets/flyers/`, and they take colours from the theme's airplane tiers instead of a mask.

## Refresh the README demos

`tools/record_demos.blood` runs each scene in a pseudo-terminal at 120 × 32, saves it as an
asciicast and renders it to `docs/demo/<scene>.gif` with
[agg](https://github.com/asciinema/agg). It needs Linux or macOS, the `script` program,
[agg](https://github.com/asciinema/agg/releases) 1.9.0, and a folder holding a Nerd Font (for example JetBrainsMono from
<https://github.com/ryanoasis/nerd-fonts/releases>):

```bash
blood build weathrz.main --release -o weathrz
blood run tools/record_demos.blood -- --bin ./weathrz --font-dir ~/fonts/JetBrainsMono  # every scene
blood run tools/record_demos.blood -- --bin ./weathrz --font-dir ~/fonts/JetBrainsMono --only day,storm
```

The scenes, their places and their flags are listed at the top of the script. Each one
runs with its own config and its place's time zone, so `--date` and event showcase
times are local there. A scene can ask for the painted sky (`painted: true`) or type keys a
second after it starts (`keys: "i"` opens the details card). Without `--bin`, it records the
`weathrz` on your PATH.

## Known gaps

Small things left for later:

- The moon biker flies only while the real moon sits in the sky band between the bar and
  the roofline; a low moon keeps it home, and so do small panes.
- A low moon (and the sun) can sit behind the house or the trees: they are drawn behind
  the scene, as they would be.
- Past 2028 the moon days are calculated (tentative, about a day either way) until the
  tables get the next year's dates (see "Update the holiday dates" below); Hindu
  festivals, India's Buddha Purnima and announced days (cuti bersama, Russia's New
  Year run, China's long blocks are kept in shape) go quiet. Rule-based days keep
  going. Every 2028 moon or
  announcement date is an estimate until the governments publish (none had by 21 Oct
  2026).
- The country comes from the nearest of about 1,000 places; in a border town (Johor
  Bahru vs Singapore, Amritsar vs Lahore) check `weathrz --list-events` and set
  `[events] country` if it guessed wrong. Hong Kong, Macau and countries outside
  the 24 get the yearly events only.
- Substitute days off (US observed days, UK substitute bank holidays, Japan's furikae
  kyujitsu, Korea's daech'e gonghyuil) are not shown: each holiday shows on its own date.
- The details card keeps the location's own clock when the provider sends its UTC offset
  (Open-Meteo does); with the Met Office provider, or a reading cached before 23 Oct 2026,
  it falls back to this machine's zone.
- With `icons = "ascii"` on panes under about 90 columns, the bar drops a long holiday
  greeting to keep the weather; with Nerd icons it shrinks to the icon.
- Each flyer's hours are set by its `hours` field in `src/animation/flyers/catalogue.blood`;
  the test "every flyer keeps its hours" lists them all.
- The macOS build is compiled but untested: nobody has run it on a Mac yet.

## Update the holiday dates

Each September to December the governments publish next year's list. 2028 is in as
estimates; when a list comes out, replace that country's `dates_2028` and set
`tentative_2028 = false`. To add 2029:

1. For Indonesia, add one row per occurrence to `src/events/catalogue.blood` (`maybe(...)`
   until the isbat, then `on(...)`) and bump `LAST_YEAR` there. For the other countries, add a
   `dates_2029 = [...]` line (and `tentative_2029 = true` when the list is not official yet)
   to each holiday in `docs/holidays/group-*.md` and `observances.md`, and to `extras.md` for
   Ramadan, and add the Chinese New Year's Day to `LUNAR_NEW_YEAR` in `tools/holidays.blood`.
   Rule-based days need nothing: they are computed.
2. Run `blood run tools/holidays.blood`. It rewrites `src/events/world.blood` and
   `src/events/world_dates_tests.blood`; with `-- --check` it only says whether they are out of
   date, as CI does. Then run `blood test --release`: the test
   "every researched date falls inside its window" checks every listed date.
3. Build and install, as in the [README](README.md#from-source).

## Make a release

1. Set the version in `src/version.blood` and `package.blood`, and in the download example in
   the [README](README.md#installation).
2. Push a tag with that version, such as `v2.0.1`. The release workflow runs the CI checks,
   builds `weathrz-2.0.1-linux-x86_64.tar.gz` and `weathrz-2.0.1-macos-aarch64.tar.gz`, and
   publishes them with `SHA256SUMS`. `--self-update` looks for exactly these names, with a
   file called `weathrz` inside.

The Linux archive is built in a Debian 12 container with `BLOOD_NO_RELR=1`, so that it runs
with glibc 2.34 and newer. A binary built on a newer system may need a newer glibc.

## Ideas

In rough order of value:

1. Swap estimates for official dates as governments publish them: next year's lists
   come out between September and December, and Islamic days in countries that sight the
   moon can still move a day (see the notes in `docs/holidays/`).
2. More languages behind `language = "..."` (every word is in `src/text.blood` and the
   greetings in `src/events/`).
3. More countries: a country is a block of holidays in `docs/holidays/`, a row in
   `src/events/country.blood`, a flag in `src/animation/holidays/flagpole.blood` and a few
   border anchors in `assets/places.txt` (group-d to group-f
   show what a country needs).
