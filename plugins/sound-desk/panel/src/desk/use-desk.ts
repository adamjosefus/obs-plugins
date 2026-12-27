import { useEffect, useState } from "react";
import { changeFilter, listen } from "./connection.ts";
import type { Changes, DeskState, Kind, Meters } from "./protocol.ts";

const SILENCE: Meters = { spectrum: null, comp: null };
const REMEMBERED = "sound-desk-source";
/** How long our own change wins over what the plugin reports. */
const SETTLE_MS = 700;

type Draft = { readonly value: number; readonly at: number };
type Drafts = Readonly<Record<Kind, Readonly<Record<string, Draft>>>>;
const NO_DRAFTS: Drafts = { eq: {}, comp: {} };

const remembered = () => {
  try {
    return localStorage.getItem(REMEMBERED) ?? "";
  } catch {
    return "";
  }
};

const remember = (source: string) => {
  try {
    localStorage.setItem(REMEMBERED, source);
  } catch {
    // Private mode: the panel just starts with the first source next time.
  }
};

const fresh = (drafts: Drafts, now: number): Drafts => {
  const keep = (kind: Kind) =>
    Object.fromEntries(Object.entries(drafts[kind]).filter(([, { at }]) => now - at < SETTLE_MS));
  return { eq: keep("eq"), comp: keep("comp") };
};

/** Settings as the user sees them: the plugin's, with changes still on the way on top. */
export const withDrafts = <P extends Readonly<Record<string, { readonly value: number }>>>(
  params: P,
  drafts: Readonly<Record<string, Draft>>,
): { readonly [K in keyof P]: number } => {
  const values = Object.entries(params).map(([key, { value }]) => [key, drafts[key]?.value ?? value]);
  return Object.fromEntries(values);
};

/**
 * The source to show: the wanted one whenever OBS has it, else what the plugin
 * picked. OBS drops its sources while it restarts or switches scene collections.
 */
export const follow = (wanted: string, { source, sources }: Pick<DeskState, "source" | "sources">): string =>
  sources.some(({ id }) => id === wanted) ? wanted : source;

export const useDesk = () => {
  const [wanted, setWanted] = useState(remembered);
  const [source, setSource] = useState(wanted);
  const [state, setState] = useState<DeskState | null>(null);
  const [meters, setMeters] = useState(SILENCE);
  const [online, setOnline] = useState(true);
  const [drafts, setDrafts] = useState(NO_DRAFTS);

  useEffect(
    () =>
      listen(source, {
        onOnline: (now) => {
          setOnline(now);
          if (!now) setMeters(SILENCE);
        },
        onMeters: setMeters,
        onState: (next) => {
          const shown = follow(wanted, next);
          setState(next);
          setDrafts((old) => (shown === source ? fresh(old, Date.now()) : NO_DRAFTS));
          setSource(shown);
          // Nothing chosen yet: stay with the first source we get.
          if (wanted === "") setWanted(shown);
        },
      }),
    [source, wanted],
  );

  // The plugin reports changes only once. If one arrived while our own was still
  // winning, nothing else would bring it to light.
  useEffect(() => {
    if (Object.keys(drafts.eq).length + Object.keys(drafts.comp).length === 0) return;
    const timer = setTimeout(() => setDrafts((old) => fresh(old, Date.now())), SETTLE_MS);
    return () => clearTimeout(timer);
  }, [drafts]);

  const selectSource = (id: string) => {
    remember(id);
    setDrafts(NO_DRAFTS);
    setMeters(SILENCE);
    setWanted(id);
    setSource(id);
  };

  const change = (kind: Kind, changes: Changes) => {
    const at = Date.now();
    const added = Object.fromEntries(Object.entries(changes).map(([key, value]) => [key, { value, at }]));
    setDrafts((old) => ({ ...old, [kind]: { ...old[kind], ...added } }));
    changeFilter({ source, kind }, changes);
  };

  return { source, state, meters, online, drafts, selectSource, change };
};
