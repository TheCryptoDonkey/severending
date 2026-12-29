# Waiting only as long as somebody needs

This is one answer to [Fair warnings in multiplayer](network-fairness.md): another rule for how much longer an
attack winds up when a partner sees it late. It is built into the host, switched off, and measured against the
released rule. `PACE` in `crates/sev-sim/src/tune.rs` switches it on.

## The idea

The released rule adds a partner's whole delay to every attack that can reach them, up to 12 ticks, whatever
the attack. Two things follow.

- A Sprinter's charge winds up for 54 ticks. Even 300 ms away a partner has time to answer it, but it still
  winds up for 12 more, and everybody waits.
- A hand's grab winds up for 27. Over a poor link 12 more are too few, and the partner is hit whatever they
  do.

The proposed rule, `Pace::Proven`, asks two other questions.

1. **What is missing?** To answer an attack 330 ms after seeing it takes 25 ticks from the moment the host can
   use the answer. A wind-up that is long enough already gets nothing. A short one gets what it lacks, 17
   ticks at the most.
2. **Have they seen this one?** The host knows which snapshots a phone has confirmed. While a partner whom the
   attack can reach has confirmed none since it began, the wind-up goes on growing, a tick at a time, up to
   the same 17. That covers the packet that was lost just then, which no average knows of.

A phone that has gone quiet for half a second longer than usual is not waited for. The messages stay as they
are: only the host decides differently, and a partner's phone is told the length of a wind-up in every
snapshot already.

## What it does

Seven attacks, 60 of each per link and rule, run through the real host and guest over simulated links. An
attack is fair if it hurts whoever stands still, and if somebody who sets off 330 ms after it shows on their
own screen, or later, still gets away. The second number is how many ticks longer it wound up on average. The
"17" rule is the released one with up to 17 ticks for grabs and trips.

| Link | Released | 17 for grab and trip | Proposed |
|---|---:|---:|---:|
| Good Wi-Fi | 100 %, +4.0 | 100 %, +4.0 | 100 %, +0.9 |
| Bluetooth | 100 %, +7.0 | 100 %, +7.0 | 100 %, +2.0 |
| Bad Wi-Fi | 99.8 %, +12.0 | 100 %, +12.3 | 100 %, +5.3 |
| Poor Bluetooth | 66.4 %, +12.0 | 81.0 %, +13.4 | 85.7 %, +10.6 |
| Internet, 80 ms there and back | 100 %, +8.0 | 100 %, +8.0 | 100 %, +2.0 |
| Internet, 150 ms | 100 %, +12.0 | 100 %, +12.2 | 100 %, +4.4 |
| Internet, 220 ms | 82.4 %, +12.0 | 100 %, +13.4 | 100 %, +7.3 |
| Internet, 300 ms | 63.6 %, +12.0 | 80.2 %, +13.4 | 88.1 %, +9.9 |
| Good Wi-Fi, nothing for 100 ms | 95.0 %, +4.2 | 95.0 %, +4.2 | 100 %, +1.4 |
| Good Wi-Fi, nothing for 200 ms | 87.1 %, +4.2 | 87.1 %, +4.2 | 99.8 %, +2.8 |
| Internet, 80 ms, nothing for 200 ms | 86.4 %, +8.1 | 86.4 %, +8.1 | 98.6 %, +4.4 |

Both halves are needed. The first alone, `Pace::Missing`, is cheaper still, but through the three short
silences it is fair in only 90.5, 81.2 and 75.5 %: worse than the released rule.

What a poor link costs the others: a minute of a full fight with four bots, 60 times, one of them on a poor
link. Mean ticks added to each attack:

| The one / two others / the fourth on the host | On the one: released | proposed | On the others: released | proposed |
|---|---:|---:|---:|---:|
| 12 ticks late / 4 late | 12.0 | 0.6 | 3.6 | 0.1 |
| 22 ticks late / 4 late | 12.0 | 1.9 | 3.6 | 0.1 |
| silent / 4 late | 12.0 | 0.0 | 3.6 | 0.1 |
| 22 ticks late / 8 late | 12.0 | 1.9 | 6.2 | 0.3 |

These are lower than in the first table because most attacks in a real fight are long ones.

## What it costs

- **Enough time instead of the same time.** The released rule gives a partner nearly as long as the host has: a
  tenth of a second less at the most, on links up to ordinary Bluetooth. This one promises 330 ms and the way
  out, no more. Grabs and trips stay within that tenth there. On the other attacks a partner over Bluetooth has
  0.11 to 0.16 s less than the host, and over good Wi-Fi 0.06 to 0.10 s (four of each attack). On a charge that
  still leaves plenty: 0.92 s at the least over poor Bluetooth. Whether enough is enough is a choice about the
  game, not a measurement.
- **A strike can move after it is on the screen.** The released rule settles it in the first tick, so it never
  moves. With this one, a partner sees 5 strikes in 100 put off after they were first shown on good Wi-Fi, 20
  on Bluetooth, 23 on bad Wi-Fi, 26 on poor Bluetooth and 14 to 28 over the internet. In nine attacks out of
  ten that is at most 1 tick on Bluetooth and 3 on the worst links. The most was 12. The pose and the ring on
  the floor follow the new length, so they can step back a little: never by more than 1 % of the wind-up on
  good Wi-Fi, Bluetooth or up to 150 ms, but in 2 attacks of 100 on bad Wi-Fi, 5 at 220 ms, 9 at 300 ms and 17
  over poor Bluetooth, there by up to 8.8 %. After 200 ms of silence it was up to 15.8 %. Warning sounds that
  come in several beats are spaced when they begin and do not follow.
- **Blows cut short.** A partner is shown slightly more blows that the host had already stopped: over 100
  seeds, one in 48 on Bluetooth instead of one in 54, and one in 30 on bad Wi-Fi instead of one in 33. The
  limit in `cut_short` is one in 50, so that test fails on Bluetooth.
- **Bumps.** Over 100 seeds as many are put right by 0.15 m or less as before (94.7, 94.0 and 92.9 of 100 with
  two, three and four phones on good Wi-Fi, against 93.8, 94.2 and 93.1). With much lying about on bad Wi-Fi,
  95 of 100 bumps are told with the two drawn at most 0.153 m apart, against 0.144. The limit in `bumps` is
  0.15, so that test fails.
- **Somebody who cheats** by confirming everything some 50 ticks late gets 17 ticks more on every attack, on
  charges too. Today 12 is the most. That holds everybody up, as it does today.

## What is still not fair

Over 300 ms and over poor Bluetooth, trips and grabs run into the limit of 17: four to five in ten of them are
still not fair. With a limit of 24 (`NEED_MOST`) the 300 ms link is fair in 100 % at +11.1 and poor Bluetooth
in 98.8 % at +12.2, and nothing changes on the better links. A grab then winds up for up to 51 ticks instead
of 27, which has to be looked at on a phone before anybody decides. The lab's deferred contact would be for
what is left after that.

Sending a snapshot at once when an attack begins, `Pace::ProvenUrgent`, brings the 300 ms link to 91.0 % and
poor Bluetooth to 91.2 % with the limit of 17. What it adds to the traffic is not measured.

## What this does not show

- Every link is simulated. Nothing here has run on a phone, and the internet links are guesses: steady delay,
  jitter and loss, the same both ways.
- "Seen" means that the phone confirmed the snapshot. Whether it drew it, the host cannot know.
- The staged attacks have one attacker and one partner. The full fight is four bots with steady delays in the
  simulation alone, without a network.
- The rule was tuned on other seeds than those in the tables. An earlier set of fresh seeds showed that phones
  over poor Bluetooth were taken for silent too soon. That was put right, and the tables were made anew with
  seeds that had not been used.

## Trying it

```sh
SEV_NET_SEEDS=60 cargo test --release -p sev-net fair:: -- --nocapture --test-threads=1
cargo test --release -p sev-sim --test pace
```

The first prints both tables and what is said here about the screen. It fails if the proposed rule is less fair
than the released one on any link, loses more than one in twenty of any one attack, or winds up longer on
average. For the figures with a limit of 24, change `NEED_MOST` first.

With `PACE` as it is, `Flat`, the whole suite gives the same result as before this change. It was run on
macOS, where `lan.rs` needs a small fix to build and the same 19 tests fail with and without this change. With
`PACE` set to `Proven`, 21 more fail:

- 15 hold the released rule to its own figures: that no other is switched on, that a wind-up is longer by
  exactly the whole delay, or how much time a partner loses over a link. The two that look for a way out in the
  Bathhouse and at the Fair are among them. They still find one every time, and fail on the length alone.
- 3 ask that a partner has nearly as long as the host:
  `a_partner_gets_out_of_every_short_attack_that_the_host_gets_out_of` and both of
  `a_partner_can_wait_nearly_as_long_as_the_host`. This rule gives that up on purpose. In the first, a partner
  still gets out every time, with up to 0.16 s less than the host where 0.1 is allowed.
- `cut_short` and `bumps::whoever_joined_hears_of_their_own_bumps_at_once_and_only_once`, as above.
- `felt::a_bump_hardly_puts_anybody_right_over_good_wifi`, which is just under its limit of 95 of 100 with
  either rule over 100 seeds.
