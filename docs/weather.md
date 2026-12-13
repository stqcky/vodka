# Weather fix (game build 1.0.2.1)

The game's weather can stay on one preset (usually clear and sunny) for a whole playthrough, and its season can
stay on the first chapter's winter. The game itself does this, on the consoles as well; VODKA does not cause it.
The `weather_fix` option fixes six faults behind it. It is **off by default** and experimental.

## Turning it on

Use any one of these, then start (or restart) the game:

- the launcher: **Settings → Game & Paths → Dynamic Weather Fix (Experimental)**;
- in the game: **F10 → Picture → Weather fix → on**;
- `weather_fix = on` in `settings.ini`;
- `LARP_WEATHER_FIX=1`. `LARP_WEATHER_FIX=0` forces it off, whatever the file says.

The variable wins over the file. The launcher sets `LARP_WEATHER_FIX=1` when its toggle is on, and sets nothing when
it is off, so the F10 row and `settings.ini` decide then.

The option is read once, at start. `play.log` then has one line: `weather fix: on for build 1.0.2.1 ...`, or the
reason it was left out. On any other game build nothing is read or changed.

## What it does

| The game's fault | What the fix does |
|---|---|
| A timed weather hold is cleared after its end time only on a path the weather update skips while a weather type is forced or frozen, so the hold stays. | Clears a hold that the game's own test says is past, the same way the game does. |
| Scripts force a weather type (missions and activities do, on purpose), and some never let go. | Lets go of it through the game's own release (which also ends a freeze) when it is still on ten in-game minutes after a save (the game does not save during a mission), or after a whole in-game day. Never while a timed transition or hold runs. |
| The season stays the first chapter's winter whatever the story's progress, and saves keep it. | Asks the game, through its own function, for the season of the furthest story chapter reached. Only forward; only at start, after a load or a time skip, or at a new chapter; and never over a season a script has picked since. |
| After a forced weather, the game writes the hold's end from the clock without the weather's day and time offsets, and leaves the time offset out of its looks at the schedule. The weather then stays for days, or changes at once, after a mission. | The hold is made from the same shifted clock the game tests it against, and the looks at the schedule add the time offset. |
| The previous day of day 0 wraps around (`(day - 1) % n` on an unsigned day). | Takes `(day + n - 1) % n`. |
| Clearing a persistent weather type with none forced leaves the timed transition's persist flag set, so the transition keeps the weather. | Clears the flag. |

The game's schedule still decides each day's weather. It has four seasons of two cycles each, and every cycle has
dozens of authored 24-hour patterns. An in-game day is about 48 minutes. Winter is mostly clear by design; the later
seasons bring the showers and storms. So after turning the fix on, expect the sky to start changing within an in-game
day or two, not at once.

Not covered: rain falling under a clear sky, or a rainy sky with no rain. That is a different report, and nothing
here changes how weather is drawn.

## What it touches

- One hook at the entry of the game's weather update. Before it is placed, 23 instructions of the game that use the
  addresses involved, and the first bytes of the four functions hooked or called, are compared with build 1.0.2.1's.
- Six places in the game's weather code, rewritten in place: the release's hold and its two probes of the schedule,
  the hand-back's look at the schedule (each a call to a small stub of ours that adds the offsets), the previous
  day, and the persist flag's clear (each the same length as before). All six, and the first bytes of the four
  functions they are in, are compared before anything is written. They are written together or not at all, and taken
  back if the hook cannot be placed.
- One difference anywhere places nothing.
- No file is written and no save is edited. The season and the released lock are set through the game's own
  functions, so a save made afterwards holds them as it holds any season the game sets itself. Turning the fix off
  does not take a season back. The in-place fixes change only code, so a save made with the fix on loads with it off.
- The game's tables behind pointers are copied before they are looked at, with their sizes capped. A table that is
  not as expected leaves the weather alone.

Lines in `play.log` when it acts: `weather fix: cleared an expired weather hold`, `weather fix: let go of a weather
lock a script left behind`, `weather fix: season set to <season>, as the story stands`.

## Credits

- lowbit/ps5-gta6-weather (GPL-3.0-only): the analysis of the first three faults, and the logic for the expired
  hold, the locks left behind and when a season is asked for, ported from it.
- VI-Patch "Weather fix" 3.3 by ZiZc3, TaPiOn- and idarius: the story flags and the season each stands for.
- sov87/larp-weather-fix (GPL-3.0-or-later): the forward-only season and the release through the game's own
  function follow it; it also led to the schedule fixes.
- LarpCity (larpcity/larp): the module, commit 9dfdfee8 by gamingwithhomie with FIocker and boludoz, which
  combines PR 4458 (boludoz, from lowbit's), PR 3744 (FIocker: the hook, the address checks, the season through the
  game's own function) and PR 3715 (maxdoorman, from sov87's).
- PengVIn PR #1209: the three in-place schedule fixes, as ported to VIctory-xmem in commit def1129
  (Tim-van-Oudheusden), with its tests.

VODKA's earlier weather fix (from vodka-rdna, a port of sov87/larp-weather-fix) is replaced by this one.
