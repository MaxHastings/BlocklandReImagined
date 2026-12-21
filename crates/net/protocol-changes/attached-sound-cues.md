`CueKind::AttachedSound` and `CueKind::StopAttachedSound`: sounds attached to
a moving object (`sound_on`, `stop_sound_on`), and stopping them. A vehicle's
horn beep (the driver's trigger) rides `AttachedSound` too, so the beep follows
the kart instead of sounding at the spot it came from; a non-looping attached
sound's voice ends with its clip and its bookkeeping ends with it.
