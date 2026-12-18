// Simple package-owned bases and measured local appliance. No random events.
// The host's Environment window sets a volume per ambience track: every
// bed names its track, while the placed locals keep their authored volume.
fn track(clip) {
    if clip == "indoor-base" { return "interior"; }
    return "exterior";
}
fn on_tick() {
    if get("started") { return; }
    let p = palette();
    for clip in p.beds {
        play_ambient_all("ma/"+clip, "map_ambience:"+clip, #{fade:2.0,environment:track(clip)});
    }
    for local in p.locals {
        play_ambient_all("ma/"+local.clip, "map_ambience:"+local.clip, #{fade:2.0,at:local.at});
    }
    set("started",true);
}
