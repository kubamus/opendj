// The usage stats check (functions/api/_schema.js): what openDJ sends is
// taken, and odd setup values are cleared rather than losing the week.
import { test } from "node:test";
import assert from "node:assert/strict";
import { check, week } from "../functions/api/_schema.js";

const payload = (over = {}) => ({
  schema: 1,
  version: "0.9.8",
  channel: "release",
  os: "macos",
  arch: "aarch64",
  install_age: "2-4",
  minutes_played: "60-299",
  long_sets: 2,
  layouts: ["2-Deck"],
  features: ["sync", "loops"],
  controllers: ["Pioneer DDJ-FLX4"],
  buffer: 256,
  sample_rate: 48000,
  graphics: "Metal",
  dropouts: "0",
  crashes: "0",
  ...over,
});

test("a usual payload is taken as sent", () => {
  assert.deepEqual(check(payload()), payload());
});

test("bundled names with colons are kept", () => {
  const names = ["Allen & Heath Xone:K2 - Mixer", "Allen & Heath Xone:K2 - 2 Decks"];
  assert.deepEqual(check(payload({ controllers: names })).controllers, names);
});

test("odd setup values are cleared, not turned away", () => {
  const p = check(payload({ buffer: 480, sample_rate: 32000, graphics: "Software", controllers: ["Ünïcode", "other"] }));
  assert.equal(p.buffer, null);
  assert.equal(p.sample_rate, null);
  assert.equal(p.graphics, null);
  assert.deepEqual(p.controllers, ["other"]);
});

test("a wrong shape is still turned away", () => {
  assert.equal(check(payload({ extra: 1 })), null);
  assert.equal(check(payload({ schema: 2 })), null);
  assert.equal(check(payload({ os: "amiga" })), null);
  assert.equal(check(payload({ layouts: ["Nope"] })), null);
  assert.equal(check([]), null);
});

test("weeks start on Monday", () => {
  assert.equal(week(new Date("2026-12-16T04:00:00Z")), "2026-12-14");
  assert.equal(week(new Date("2026-12-14T00:00:00Z")), "2026-12-14");
});
