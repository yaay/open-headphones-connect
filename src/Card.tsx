import { useEffect, useRef, useState } from "react";
import { backend } from "./backend";
import { BatteryGlyph, Button, Glyph, IconButton } from "./controls";
import { Headphones, useCountUp } from "./Headphones";
import { Headphones3D } from "./Headphones3D";
import {
  headlineBattery,
  headsetOf,
  type Battery,
  type Finish,
  type PairingOffer,
  type Snapshot,
} from "./types";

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

/** What the card says and offers while headphones nearby are waiting to be paired. */
function OfferDetails({ offer }: { offer: PairingOffer }) {
  const working = offer.stage === "working";
  const failed = offer.stage === "failed";
  const says = working
    ? (offer.message ?? "Pairing…")
    : failed
      ? (offer.message ?? "Pairing didn't work.")
      : "Not paired with this PC";
  return (
    <div className="card-details card-offer">
      <p className="card-status" role={failed ? "alert" : "status"}>
        {says}
      </p>
      {/* The button keeps its place while the pairing is under way, with the spinner in it. */}
      <Button accent busy={working} label={working ? "Pairing" : undefined} className="card-pair" onClick={backend.pairNow}>
        {working ? null : failed ? "Try again" : "Pair"}
      </Button>
    </div>
  );
}

/**
 * The card that slides up when the headphones connect: their name, a 3D
 * model that spins into place, then the battery level and noise mode.
 *
 * With an `offer` it is the card for headphones in pairing mode nearby, not
 * yet paired with this PC: their name and model, and a Pair button. Once
 * they are paired and connected it goes on as the connect card.
 */
export function Card(props: { snapshot: Snapshot; offer?: PairingOffer | null; finish: Finish; visible: boolean }) {
  const { snapshot, finish, visible } = props;
  const offer = props.offer ?? null;
  const battery = offer ? null : headlineBattery(snapshot);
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
  // An offer stays until it is answered or withdrawn.
  const offered = offer !== null;
  useEffect(() => {
    if (!visible || offered) return;
    let timer: ReturnType<typeof setTimeout>;
    const arm = (delay: number) => {
      timer = setTimeout(() => {
        if (hovering.current) arm(1200);
        else leave(() => backend.dismiss());
      }, delay);
    };
    arm(STAY_MS);
    return () => clearTimeout(timer);
  }, [visible, offered]);

  // The offer ended while the card was up. Paired: they are connected by now
  // and the card goes on as the connect card. Otherwise they left pairing
  // mode, and the card leaves too.
  const hadOffer = useRef(offered);
  const connected = snapshot.phase === "connected";
  useEffect(() => {
    if (hadOffer.current && !offered && !connected) leave(() => backend.dismiss());
    hadOffer.current = offered;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [offered]);

  // Closing an offer turns it down.
  const close = () => {
    if (offered) backend.declinePairing();
    leave(() => backend.dismiss());
  };

  return (
    <div
      className={`card ${visible ? "card-in" : ""} ${leaving ? "card-leaving" : ""}`}
      // The connect card opens the controls when pressed; an offer has its own button.
      role={offered ? undefined : "button"}
      tabIndex={0}
      title={offered ? undefined : "Open controls"}
      onPointerEnter={() => (hovering.current = true)}
      onPointerLeave={() => (hovering.current = false)}
      onClick={offered ? undefined : () => backend.openPanel()}
      onKeyDown={(event) => {
        if (!offered && (event.key === "Enter" || event.key === " ")) backend.openPanel();
        if (event.key === "Escape") close();
      }}
    >
      <IconButton glyph="close" label="Close" className="card-close" onClick={close} />

      <h1 className="card-name">{offer ? offer.name : (snapshot.deviceName ?? "Sony headphones")}</h1>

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
            headset={offer ? offer.name : headsetOf(snapshot)}
            play={visible}
            onUnavailable={() => setFlat(true)}
          />
        )}
        <div className="card-shadow" />
      </div>

      {offer ? (
        <OfferDetails offer={offer} />
      ) : (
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
      )}
    </div>
  );
}
