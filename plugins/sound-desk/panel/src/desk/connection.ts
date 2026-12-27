// Live link to the plugin.
import { Effect, Either, Fiber, Schedule, Schema, Stream } from "effect";
import { type Changes, DeskState, type Kind, Meters } from "./protocol.ts";

export type Listeners = {
  readonly onState: (state: DeskState) => void;
  readonly onMeters: (meters: Meters) => void;
  readonly onOnline: (online: boolean) => void;
};

const decodeState = Schema.decodeUnknownEither(Schema.parseJson(DeskState));
const decodeMeters = Schema.decodeUnknownEither(Schema.parseJson(Meters));

type Message = (listeners: Listeners) => void;

const messages = (url: string) =>
  Stream.async<Message>((emit) => {
    const events = new EventSource(url);
    const forward = (message: Message) => void emit.single(message);
    events.addEventListener("open", () => forward((l) => l.onOnline(true)));
    // The browser reconnects by itself.
    events.addEventListener("error", () => forward((l) => l.onOnline(false)));
    events.addEventListener("state", ({ data }) =>
      forward((l) => Either.match(decodeState(data), { onLeft: console.error, onRight: l.onState })),
    );
    events.addEventListener("meters", ({ data }) =>
      forward((l) => Either.match(decodeMeters(data), { onLeft: console.error, onRight: l.onMeters })),
    );
    return Effect.sync(() => events.close());
  });

/** Follows one source. Returns a function that hangs up. */
export const listen = (source: string, listeners: Listeners, base = ""): (() => void) => {
  const url = `${base}/events?${new URLSearchParams({ source })}`;
  const fiber = Effect.runFork(Stream.runForEach(messages(url), (tell) => Effect.sync(() => tell(listeners))));
  return () => void Effect.runFork(Fiber.interrupt(fiber));
};

const post = (path: string, params: Readonly<Record<string, string>>, base: string) =>
  Effect.tryPromise((signal) =>
    fetch(`${base}${path}?${new URLSearchParams(params)}`, {
      method: "POST",
      headers: { "X-Sound-Desk": "1" },
      signal,
    }),
  ).pipe(
    Effect.timeout("2 seconds"),
    Effect.retry({ times: 2, schedule: Schedule.exponential("50 millis") }),
    Effect.catchAll((error) => Effect.sync(() => console.error("Sound Desk:", error))),
  );

type Target = { readonly source: string; readonly kind: Kind };

export const addFilter = (target: Target, base = ""): void => void Effect.runFork(post("/add", target, base));

export const enableFilter = (target: Target, on: boolean, base = ""): void =>
  void Effect.runFork(post("/enable", { ...target, on: on ? "1" : "0" }, base));

// Dragging produces changes faster than they can be sent. Only the newest value
// of each setting waits, and requests go one by one, so none overtakes another.
const waiting = new Map<string, { readonly target: Target; readonly changes: Changes; readonly base: string }>();
const worker = { busy: false };

const sendWaiting = Effect.gen(function* () {
  for (let next = waiting.entries().next(); !next.done; next = waiting.entries().next()) {
    const [key, { target, changes, base }] = next.value;
    waiting.delete(key);
    const values = Object.fromEntries(Object.entries(changes).map(([name, value]) => [name, String(value)]));
    yield* post("/set", { ...target, ...values }, base);
  }
  worker.busy = false;
});

export const changeFilter = (target: Target, changes: Changes, base = ""): void => {
  const key = `${target.kind} ${target.source}`;
  waiting.set(key, { target, base, changes: { ...waiting.get(key)?.changes, ...changes } });
  if (!worker.busy) {
    worker.busy = true;
    Effect.runFork(sendWaiting);
  }
};
