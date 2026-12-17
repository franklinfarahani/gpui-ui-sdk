import { expect, test } from "bun:test";
import { distanceFromViewport, plan, type DemoView } from "../../src/lib/demo-plan";

const view = (key: string, over: Partial<DemoView> = {}): DemoView => ({
  key,
  live: false,
  wanted: true,
  focused: false,
  distance: 0,
  ...over,
});

test("starts every wanted demo while there is room", () => {
  const views = ["a", "b", "c"].map((key, i) => view(key, { distance: i }));
  expect(plan(views)).toEqual({ start: ["a", "b", "c"], evict: [] });
});

test("starts nothing nobody wants", () => {
  expect(plan([view("a", { wanted: false })])).toEqual({ start: [], evict: [] });
});

test("at the cap a nearer demo takes the slot of the furthest live one", () => {
  const live = Array.from({ length: 8 }, (_, i) =>
    view(`live${i}`, { live: true, wanted: false, distance: 1000 + i }),
  );
  const result = plan([...live, view("near", { distance: 0 })]);
  expect(result).toEqual({ start: ["near"], evict: ["live7"] });
});

test("a far demo never evicts a nearer live one", () => {
  const live = Array.from({ length: 8 }, (_, i) => view(`live${i}`, { live: true, distance: i }));
  expect(plan([...live, view("far", { distance: 500 })])).toEqual({ start: [], evict: [] });
});

test("the focused demo is never evicted, however far", () => {
  const live = Array.from({ length: 8 }, (_, i) => view(`live${i}`, { live: true, distance: i }));
  live[7] = view("focus", { live: true, focused: true, distance: 9000 });
  const result = plan([...live, view("near", { distance: 0 })]);
  expect(result.evict).not.toContain("focus");
  expect(result.evict).toEqual(["live6"]);
});

test("a live demo wins a tie, so nothing restarts without cause", () => {
  const live = Array.from({ length: 8 }, (_, i) => view(`live${i}`, { live: true }));
  expect(plan([...live, view("same")])).toEqual({ start: [], evict: [] });
});

test("a live demo that nobody wants stays while there is room", () => {
  expect(plan([view("a", { live: true, wanted: false, distance: 5000 })])).toEqual({
    start: [],
    evict: [],
  });
});

test("the cap can be set", () => {
  expect(plan([view("a"), view("b", { distance: 1 })], 1)).toEqual({ start: ["a"], evict: [] });
});

test("distance is zero while any part shows", () => {
  expect(distanceFromViewport(-50, 100, 800)).toBe(0);
  expect(distanceFromViewport(900, 1200, 800)).toBe(100);
  expect(distanceFromViewport(-400, -100, 800)).toBe(100);
});
