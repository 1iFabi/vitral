return Group({
  style: { display: "flex", alignItems: "center", gap: "4px", fontVariantNumeric: "tabular-nums" },
  content: [
    Icon({ name: isMuted ? "IoVolumeMuteOutline" : volume >= 0.5 ? "IoVolumeHighOutline" : "IoVolumeLowOutline" }),
    (volume * 100).toFixed(0),
    defaultInputDevice && inputIsMuted ? Icon({ name: "IoMicOffOutline" }) : null,
  ],
});
