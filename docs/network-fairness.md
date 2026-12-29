# Fair warnings in multiplayer

A player sees a hand reach for their ankles, swipes up and still gets hit. Did they move too late, did the
phone freeze, or did the jump reach the host too late? The goal is to tell these cases apart and give someone
who reacts in time a real way out.

**The target is a playable response 330 ms after the first clear warning.** If the player is free to move,
the right action at that point must let them escape the same attack. Check the action the host actually used
and the outcome. An attack that disappeared, a shield that absorbed it or an input guessed by the host
cannot demonstrate a successful escape.

Start with two to four players on Wi-Fi or a hotspot and two on Bluetooth. Keep the same goal for
future play over the internet, where long delays can differ in each direction. The game currently
supports local play. This branch adds an offline experiment only.

## Try it

Use Python 3 and Rust 1.82 or newer. We recommend the current stable Rust release.
Run these commands from the repository root.

```sh
python3 tools/network-lab/check.py
python3 tools/network-lab/check.py --mutations
```

The first command runs 22 tests. The second repeats the tests and checks that they reject four broken
versions. These allow a jump to clear too early, shorten the reaction time, accept a different attack or reward
stale acknowledgements. Both commands use a temporary directory. They need no downloads, Android tools,
game build or running network.

Read the output of `uplink_gap_and_healthy_control` first. The clock in this example runs at 60 ticks per
second. The simulation applies movement before checking hits. A jump first clears a low attack three ticks
after it starts.

| Event in the same hand grab | Healthy link | Delayed warning and lost return packets |
|---|---:|---:|
| Guest first sees the warning | 6.8 | 13.2 |
| Host hears the warning was shown | 14 | 21 |
| First real poll at least 330 ms after the warning | 27.1 | 33.1 |
| Host uses the jump | 36 | 64 |
| Hand strikes | 44 | 44 |
| Outcome with a jump | Dodge at 44 | Deferred defense at 67 |
| Outcome without a jump | Hit at 44 | Hit at 67 |

In the delayed case the host has heard about the warning for 23 ticks when the hand strikes. The response
has yet to arrive. Elapsed time would make the hit look fair. The second column of results shows the
tradeoff of waiting up to 400 ms for this one player's outcome. Their jump works in assisted play, but the
decision comes 23 ticks after the original strike. Count that delay separately from an on-time dodge.

## What players should experience

- **Keep controls responsive.** The host and other guests should still move, attack and dodge on time. A slow
  phone must not stop every fight, extend every warning or grant a shield against unrelated blows.
- **Explain trouble while it matters.** Before starting, warn about a connection that cannot support fair
  play. During a round, show which player is affected and whether their input is pending, they are reconnecting
  or they can rejoin. Use text as well as colour. Give them a clear way to leave.
- **Distinguish a slow phone from a slow link.** When frames or touch polling stop, explain that the phone
  is struggling. When the phone keeps polling and packets arrive late, explain that the connection is slow.
  Say the cause is uncertain when the evidence cannot distinguish them.
- **Protect the result.** Show when play becomes assisted. Late choices must not earn records, lanterns,
  unlocks or shared score credit. Do not end the whole round because a counter of missed hits filled up.
  Someone who repeatedly drops out must not gain a renewable shield or avoid danger indefinitely.

These are goals for the game. The experiment has no user interface or saved scores.

## What the experiment checks

[The cases](../tools/network-lab/cases.rs) run each attack twice from the same state, changing only the
jump. The same piece must strike the same target through the original active ticks. Without the jump the
same contact must hurt or trip the guest. The host and other players must match a reference copy of the
game's hit rules on every tick.

The schedules combine nine timing profiles, two short attacks, two polling rates and parties of two,
three or four. One guest has impaired timing. The extra wind-up is set explicitly in the fixture.

| Extra ticks | Paired cases | On-time dodges | Deferred defenses | Unresolved withdrawals |
|---|---:|---:|---:|---:|
| 12 | 108 | 36 | 48 | 24 |
| 17 | 108 | 48 | 48 | 12 |

The reference clears the same 36 and 48 on-time jumps respectively. These deliberately difficult examples
do not estimate how often trouble occurs in real games. The longer wind-up is a comparison setting.
We still need to measure its effect on the rest of the fight.

[The timing rules](../tools/network-lab/window.rs) keep a separate decision for each warning and player.
The guest records the first complete input at least 330 ms after presentation, including an explicit
decision to do nothing. [The codec](../tools/network-lab/sidecar.rs) repeats it beside ordinary inputs.
[The queue](../tools/network-lab/response_queue.rs) checks action order and uses a recovered command
once, on the current tick. A guessed input cannot stand in for a missing command.

The host can verify packet history. Only the guest can observe its own display and touch polling.
A failed frame, lost focus or a long gap between polls breaks the interval. The experiment uses a
conservative 50 ms gap. The host never subtracts timestamps from different phones. Repeated reports
of fresh pictures with stale packet acknowledgements cannot buy more delay.

When the hand strikes and the response is missing, two policies illustrate the choice.

- `CommitByContact` requires the decision to reach the host by the original contact. The affected player
  sits out if it is missing.
- `Assisted` can keep just that contact pending for at most 24 simulation ticks or 400 ms, whichever
  comes first. A late command can give a dishonest player more time to choose, so the experiment marks
  delayed outcomes as assisted. A ten-second allowance for waiting and recovery follows the player across
  reconnects. Healthy progress and a safe point are required to rejoin.

The host cannot distinguish a choice lost in transit from one made after the strike until more information
arrives. Even then a modified phone can misreport when the choice was made. No policy here proves what a
player saw.

## Useful first contributions

1. Compare `distinguish_guest_freeze_from_packet_loss` with `uplink_gap_and_healthy_control`. Add one
   deterministic pair with identical missing packets, then vary the guest's frame or touch timing alone.
   Keep the jump and no-action runs and report both outcomes.
2. Check a second threat, an ongoing sword swing or a player who must step out of a lane. Track every
   attack through its last active tick. Record a cancellation, shield or missing input separately.
3. For phone testing, try both hosting directions, a crowded scene and a single impaired guest among
   healthy players. Record first visible warning, first usable touch sample, packet arrival, input used,
   actual impact and result. Check the host's control delay, what each player was told and whether the
   round and score stayed correct. Include reconnects and a host who is already down.

The small [fixture builder](../tools/network-lab/extract.py) extracts the queue, input codec, stance
timing and collision rules from this checkout into temporary files. It compares the original hit resolver
with a copy that can defer a single contact. The scene is flat and stationary. Presentation and packet
delivery are scripted. The experiment covers hand grabs and sleeve trips. It cannot establish fairness
during a fight, moving collisions, real device stalls or a full round. Its fallback for busy players is
unsuitable for normal play. A real implementation still needs presentation evidence, protocol compatibility,
bounded traffic, safe recovery and score checks on actual phones.
