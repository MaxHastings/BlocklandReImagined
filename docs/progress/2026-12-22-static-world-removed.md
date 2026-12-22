# The unused world snapshot is gone

`Simulation::static_world` and `collision_changes_since`
(`2026-12-22-static-world.md`) were built for kart route rehearsal and the
walking bots' move onto collision faces. Karts now carry their road as track
data, and nothing shows walking bots need the move yet, so neither has a caller
in the game. Both, and the change journal behind them, are removed; git has them
if a caller appears.

Kept from that work: a brick turned in place still tells the bots' walk grid,
which its unchanged box alone did not.
