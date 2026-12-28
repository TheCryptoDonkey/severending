# Measurements

## Ten minutes of the busiest scene, 22 December 2026

Pixel 8 hosting, a laptop joined over Wi-Fi, scripted players on both. Two samurai, a rescue at the start, an open
passage. It begins with 20 whole zombies and 40 loose parts; the players' own cuts bring that to the cap of 96 pieces, about 4 of
them whole, within five seconds. Automatic quality. The phone was charging over USB and already at 39 °C.

| | First minute | Last minute |
|---|---|---|
| Frames a second | 60.0 | 57.9 |
| Time between frames, median / 95th percentile | 16.7 / 19.5 ms | 16.7 / 22.0 ms |
| Frames shown on time, by the display's own count | 3,602 of 3,603 | 3,357 of 3,480 |
| The game's own work on the processor, median | 6.1 ms | 6.2 ms |
| Quality | High, 0.85 | High, 0.72 |
| Battery | 39.0 °C | 42.5 °C |
| Android thermal status | 1, light | 3, severe |
| Memory (PSS) | 455 MB | 457 MB |

The dip is in the middle: from the fifth to the ninth minute 2 to 6% of frames took over 25 ms, while the quality stepped
down through the low tier and back.

![The busiest moment](pixel8-busiest-9m27.jpg)

## Where the drawing time goes

The same scene frozen, one player, full resolution, frame rate unlocked, on the Pixel 8. Milliseconds a frame.

| | Before | After |
|---|---|---|
| Everything on | 15.0 | 13.3 |
| 0.85 render scale (the automatic choice on phones) | 12.8 | 11.4 |
| 0.72 render scale | 10.8 | 9.8 |
| Without edge smoothing | 13.6 | 12.2 |
| Without shadows | 12.2 | 10.8 |
| Without bloom | 14.2 | 12.3 |
| Without the painted variation on scenery | 12.9 | 12.7 |

What changed: the painted variation is looked up from a small texture, the highlights need no powers, and the shadow map
is 1536 across instead of 2048.

## Two devices over Wi-Fi

Phone and laptop, each hosting in turn, through the menus and through the launch switches: finding, joining, ready, play. A
partner frozen for 3.5 s came back with the score intact; one frozen for 13 s ended the run with the last agreed result.

## Two phones, ten minutes each, 23 December 2026

Pixel 8 and OnePlus 8T side by side, both charging, scripted players in the busiest scene, automatic quality. Phone to
phone, with each hosting in turn. "Delay" is the round trip as the guest measures it.

| | Bluetooth, OnePlus hosts | Bluetooth, Pixel hosts | Wi-Fi, OnePlus hosts | Wi-Fi, Pixel hosts |
|---|---|---|---|---|
| Delay, median / 95th percentile / longest | 101 / 117 / 149 ms | 64 / 71 / 88 ms | 22 / 33 / 33 ms | 25 / 31 / 33 ms |
| Host sends | 16 kB/s | 26 kB/s | 38 kB/s | 42 kB/s |
| Guest sends | 1.2 kB/s | 1.1 kB/s | 1.6 kB/s | 1.7 kB/s |
| Pixel, frames a second, first / last minute | 59.0 / 59.9 | 59.9 / 60.0 | 60.0 / 59.4 | 59.9 / 59.9 |
| OnePlus, frames a second, first / last minute | 55.2 / 58.7 | 57.4 / 59.8 | 57.6 / 59.8 | 55.8 / 56.5 |
| Pixel battery | 35.5 to 38.4 °C | 34.4 to 36.0 °C | 34.3 to 35.5 °C | 31.3 to 34.7 °C |
| OnePlus battery | 38.5 to 40.1 °C | 33.4 to 37.6 °C | 34.4 to 38.3 °C | 31.6 to 38.0 °C |
| Code | final | one change earlier | final for Wi-Fi | before the quality change |

The change after "Bluetooth, Pixel hosts" lets a middling link carry more; two minutes on the final code gave the same delay (65 / 73 / 78 ms). "Wi-Fi,
Pixel hosts" has not been repeated since the automatic quality changed, which is why the OnePlus is slower there.

Android's thermal status: the Pixel stayed at 0 or 1, or 2 when it started warm. The OnePlus reached 3, severe, in every
ten-minute run, at 38 to 40 °C; its frame rate did not fall with it. Memory: about 450 to 475 MB on the Pixel, 155 to 180 MB on the OnePlus. The guest's
own samurai was on average within 2 mm of where the host had it, and at worst 0.7 m off for a moment. No crash, and no
touch that nobody made.

What the long runs changed:

- **Bluetooth fell seconds behind.** With the OnePlus hosting, the delay rose from 0.2 s to over 4 s after two minutes. Android's sockets take in
  about 100 kB before they push back, and all of it is old by the time it arrives. The game now limits what is on its way at
  once and follows what the link can carry (`Room` in `crates/sev-net/src/channel.rs`). Runs of 40 s had not shown it.
- **A faster connection.** The joining phone asks for short intervals and the 2M radio through a GATT client. Before, the median
  was 209 ms with the Pixel hosting and about 300 ms with the OnePlus.
- **The OnePlus hosts at a lower rate.** The link carries less in that direction, and the game sends what keeps the delay near 0.1 s: a
  completely full arena gets some 13 updates a second instead of 20.
- **Automatic quality settled for 55 frames a second.** It now steps down below 57.5 at the high tier. The OnePlus then holds the medium
  tier: real shadows, no edge smoothing, 0.72 scale.

By touch, over both: finding, joining, ready, play, pausing, leaving. By touch, over Bluetooth: matching results and Play again; pause from one
phone and resume from the other; switching to another app and back; the host's game closed in the middle of a run.

## Not measured yet

- The delay from a finger to the screen.
- A run off the charger, and what it costs the battery.
- Two phones far apart, in a pocket, or in a room full of other radios.
- A slower phone than the OnePlus 8T.
- Real players: every run above was scripted. Nobody has judged the sound or the difficulty.

## Two phones with the finished arena, ten minutes, 23 December 2026

The same two phones, scene and scripted players, with the rebuilt Lantern Fair, new characters, outlines and recorded sound.
Bluetooth, OnePlus hosting: the hardest of the four combinations above. A cool room this time, both phones on charge, starting
from 21 and 22 °C, so the temperatures do not compare with the table above; the frame rates do.

| | Pixel 8 | OnePlus 8T |
|---|---|---|
| Frames a second, first / last minute | 59.8 / 59.6 | 58.9 / 59.5 |
| Time between frames, 95th percentile / longest, last minute | 20.7 / 39 ms | 17.4 / 35 ms |
| The game's own work on the processor, median, last minute | 5.8 ms | 9.5 ms |
| Quality, first / last minute | High, 0.85 / High, 0.85 | High, 0.72 / Medium, 0.72 |
| Battery | 21.0 to 27.7 °C | 22.1 to 31.3 °C |
| Android thermal status | 0 throughout | 0 throughout |
| Memory (PSS) | 507 MB | 195 MB |
| Delay, median / 95th percentile / longest | 98 / 115 / 143 ms | 112 / 129 / 153 ms |

The host sent 15.9 kB/s and the guest 1.2 kB/s. The guest's own samurai was on average 3 mm from where the host put it; the
largest correction was 1.2 m.

## Full five-minute nights, 23 December 2026

Scripted players that fight, cut stalls, cross passages and pull each other up. After the ten minutes above, in the same room, both phones on
charge. A night that was lost early was played again at once, so every run is five and a half minutes of play.

| | Together, Wi-Fi, Pixel hosts | Together, Bluetooth, OnePlus hosts | Alone, on each phone |
|---|---|---|---|
| Pixel 8, frames a second, first / last minute | 59.9 / 59.8 | 59.8 / 59.9 | 59.9 on average |
| OnePlus 8T, the same | 60.0 / 59.7 | 60.0 / 59.5 | 59.4 on average |
| Longest time between two frames, first or last minute | 55 ms | 44 ms | 46 ms, all of it |
| Pixel battery, from / to | 24.7 / 26.4 °C | 27.2 / 29.4 °C | 29.6 / 30.6 °C |
| OnePlus battery, from / to | 26.6 / 31.7 °C | 31.6 / 33.9 °C | 33.5 / 35.0 °C |
| Android thermal status | 0 | 0 | 0 |
| Delay, median / 95th percentile | 27 / 41 ms | 71 / 116 ms | |
| Guest's own samurai, largest correction | 0.5 m | 1.1 m | |
| Pieces about, at most | 86 | 74 | |

- **The end has been seen on a phone.** The OnePlus lasted a night alone: the bell, the lanterns, 3080 points. Together they came within ten
  seconds of it. A bell rung with both phones in the night has only been tested on the computer.
- **An earlier night, warmer.** In one run the OnePlus reported thermal status 3, severe, after 285 s, at 34.4 °C battery and about 38 °C at the
  casing. It kept its frame rate. In a warm room or without a pause this is the phone to watch.
- **Quality on the OnePlus** goes between High at 0.85 and Medium at 0.72 with the size of the crowd. It used to stay on the lowest step for over a
  minute after a crowded ending; each step now has its own waiting time.

After the changes from the picture review (arrows from the attacker, round windows in the roofs, new helmets), the busiest scene again, Bluetooth,
OnePlus hosting, 105 s: Pixel 59.3 / 59.7, OnePlus 57.0 / 57.7 frames a second in the first / last minute. **The OnePlus misses the plan's 59 to 60
at Medium quality** by one or two frames, and at High 0.72 28 % of its frames came late, against 8 % in the morning. The next section
shows that this is mostly how much that phone varies from one run to the next.
A full night together on that version, Wi-Fi, Pixel hosting: Pixel 59.9 / 59.8, OnePlus 59.9 / 59.0 frames a second, delay 26 ms, batteries 28.8 and
32.9 °C at the end. The OnePlus reported thermal status 3 again a few minutes later, at 34 °C battery, with the game closed.

## How a night is paced, 300 scripted nights of each kind on the computer

| | Alone | Together |
|---|---|---|
| Nights lasted | 42 % | 46 % |
| Longest wait for somebody new after the first act | 14.7 s while there is room for more | 11.8 s |
| Longest with no whole zombie about | 3.3 s | 5.5 s |

Alone, the wait went over 15 s in 7 of the 300 nights, 30 s at worst, each time with 20 zombies already on their feet, which is as many as there may
be. On the phones the scripted pair fell before the bell in all four of their nights, ten seconds short in the best of them, so together on real phones it
may be harder than the table says. No person has played a whole night yet.

## Old against new shaders on the OnePlus, 23 December 2026, 14:15 to 14:25

The same version twice, once with the `mesh.wgsl` and `decal.wgsl` of `65188fe` (old), once with today's (new). One phone playing both samurai in the
busiest scene, seed 7, quality fixed, seconds 8 to 36 of each run. In the order old, old, old, old, new, new, old, from 26 to 33 °C battery.

| Frames a second | Old, five runs | New, two runs |
|---|---|---|
| High, 0.85 | 41.2, 41.1, 41.9, 44.0, 42.0 | 42.7, 42.7 |
| Medium, 0.72 | 57.7, 58.3, 59.9, 58.2, 58.4 | 56.7, 58.1 |

- **The new shaders are not the reason** for the two frames lost since the morning. At Medium they may cost about one, which two runs cannot prove.
- One run on this phone says no more than about two frames a second either way. Compare with several runs in turn, at fixed quality.
- It reported thermal status 3 from 32 °C battery on, and drew just as fast.
- **There is nothing to spare on this phone** in the busiest scene. A new place must not cost more to draw than the fair.
