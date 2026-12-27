import { expect, test } from "bun:test";
import { follow } from "./use-desk.ts";

const mic = { id: "mic", name: "Mic" };
const guest = { id: "guest", name: "Guest" };

test("the panel returns to the wanted source once OBS has it again", () => {
  expect(follow("mic", { source: "mic", sources: [guest, mic] })).toBe("mic");
  expect(follow("mic", { source: "", sources: [] })).toBe("");
  expect(follow("mic", { source: "guest", sources: [guest] })).toBe("guest");
  expect(follow("mic", { source: "guest", sources: [guest, mic] })).toBe("mic");
});
