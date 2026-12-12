import { useRef, useState } from "react";
import { Panel } from "../ui";
import Optimizations from "./Optimizations";

export default function Input() {
  const stamps = useRef<number[]>([]);
  const [rate, setRate] = useState<number>();

  const move = (e: React.PointerEvent) => {
    const events = e.nativeEvent.getCoalescedEvents?.() ?? [e.nativeEvent];
    const s = stamps.current;
    s.push(...events.map((x) => x.timeStamp));
    while (s.length && s[s.length - 1] - s[0] > 1000) s.shift();
    if (s.length > 20 && s[s.length - 1] > s[0])
      setRate(Math.round((1000 * (s.length - 1)) / (s[s.length - 1] - s[0])));
  };

  return (
    <>
      <Panel title="Mouse report rate">
        <div
          onPointerMove={move}
          className="h-40 rounded border border-dashed border-line flex items-center justify-center touch-none"
        >
          <span className="font-display text-3xl">
            {rate ? `≈ ${rate} Hz` : "Move the mouse fast in here"}
          </span>
        </div>
        <p className="text-mute mt-2">
          An estimate from events the app window receives. Pauses lower the number.
        </p>
      </Panel>
      <Optimizations category="Input" />
    </>
  );
}
