`Vitals::gib_impact_speed`: the host's `ragdoll-rules` gib impact speed,
so every client's ragdoll physics knows how fast a jointed body may move
when something strikes it before it comes apart (a blast's push pops the
joints at half of it). Sent always, like `gibbing`; a record that leaves
it out (an older server) defaults to the pre-setting fragility, thirty.
`Vitals::gib`'s verdict now reads the same Add-On's `gib_percent`
server-side (twice max health by default) and rides the wire unchanged.