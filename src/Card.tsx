import { useEffect, useRef, useState } from "react";
import { backend } from "./backend";
import { BatteryGlyph, Glyph, IconButton } from "./controls";
import { Headphones, useCountUp } from "./Headphones";
import { Headphones3D } from "./Headphones3D";
import { headlineBattery, headsetOf, type Battery, type Finish, type Snapshot } from "./types";

const STAY_MS = 7000;
const LEAVE_MS = 160;

function status(snapshot: Snapshot): string {
  const noise = snapshot.noise;
  if (!noise) return "Connected";
  switch (noise.mode) {
    case "noise_cancelling":
      return "Noise cancelling is on";
    case "wind":
      return "Wind noise reduction is on";
    case "ambient":
      // Some models have ambient sound without a level.
      return snapshot.maxAmbientLevel > 0
        ? `Ambient sound, level ${noise.ambientLevel - snapshot.minAmbientLevel + 1}`
        : "Ambient sound is on";
    case "off":
      return "Noise control is off";
  }
}

const SLOT_NAME = { L: "Left", R: "Right", Case: "Case" } as const;

/** One battery's level, which counts up from nothing as the card arrives. */
function CardBattery(props: { battery: Battery; slot?: keyof typeof SLOT_NAME; entrance: boolean }) {
  const { battery, slot } = props;
  const percent = useCountUp(battery.level, props.entrance);
  if (percent === null) return null;
  return (
    <p
      className={`card-battery ${slot ? "card-battery-slot" : ""}`}
      aria-label={`${slot ? `${SLOT_NAME[slot]} battery` : "Battery"} ${battery.level}%${battery.charging ? ", charging" : ""}`}
    >
      <BatteryGlyph battery={{ ...battery, level: percent }} />
      <span>
        {slot ? `${slot} ` : ""}
        {percent}%
      </span>
      {battery.charging && !slot && <span className="card-charging">Charging</span>}
    </p>
  );
}

/**
 * The card that slides up when the headphones connect: their name, a 3D
 * model that spins into place, then the battery level and noise mode.
 */
export function Card(props: { snapshot: Snapshot; finish: Finish; visible: boolean }) {
  const { snapshot, finish, visible } = props;
  const battery = headlineBattery(snapshot);
  // Earbuds have a battery each and one in the case: all of them, side by side.
  const { single, left, right, case: charger } = snapshot.battery;
  const slots = single
    ? []
    : ([["L", left], ["R", right], ["Case", charger]] as const).flatMap(([slot, level]) =>
        level ? [{ slot, level }] : [],
      );
  const [leaving, setLeaving] = useState(false);
  // Falls back to the flat drawing where 3D is not available.
  const [flat, setFlat] = useState(false);
  const hovering = useRef(false);

  const leave = (then: () => void) => {
    setLeaving(true);
    setTimeout(then, LEAVE_MS);
  };

  // Stay for a few seconds, longer if the pointer is resting on the card.
  useEffect(() => {
    if (!visible) return;
    let timer: ReturnType<typeof setTimeout>;
    const arm = (delay: number) => {
      timer = setTimeout(() => {
        if (hovering.current) arm(1200);
        else leave(() => backend.dismiss());
      }, delay);
    };
    arm(STAY_MS);
    return () => clearTimeout(timer);
  }, [visible]);

  return (
    <div
      className={`card ${visible ? "card-in" : ""} ${leaving ? "card-leaving" : ""}`}
      role="button"
      tabIndex={0}
      title="Open controls"
      onPointerEnter={() => (hovering.current = true)}
      onPointerLeave={() => (hovering.current = false)}
      onClick={() => backend.openPanel()}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") backend.openPanel();
        if (event.key === "Escape") backend.dismiss();
      }}
    >
      <IconButton
        glyph="close"
        label="Close"
        className="card-close"
        onClick={() => leave(() => backend.dismiss())}
      />

      <h1 className="card-name">{snapshot.deviceName ?? "Sony headphones"}</h1>

      <div className="card-stage">
        {flat ? (
          <Headphones
            key={visible ? "playing" : "waiting"}
            className="card-flat"
            finish={finish}
            level={battery?.level ?? null}
            charging={battery?.charging}
            entrance={visible}
          />
        ) : (
          <Headphones3D
            className="card-model"
            finish={finish}
            headset={headsetOf(snapshot)}
            play={visible}
            onUnavailable={() => setFlat(true)}
          />
        )}
        <div className="card-shadow" />
      </div>

      <div className="card-details">
        {slots.length > 0 ? (
          <div className="card-batteries">
            {slots.map(({ slot, level }) => (
              <CardBattery key={slot} battery={level} slot={slot} entrance={visible} />
            ))}
          </div>
        ) : (
          battery && <CardBattery battery={battery} entrance={visible} />
        )}
        <p className="card-status">
          <Glyph name="bluetooth" className="card-status-glyph" />
          {status(snapshot)}
        </p>
      </div>
    </div>
  );
}
