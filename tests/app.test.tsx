import { mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import App, { PAGES } from "../src/App";
import { replies } from "./fixtures";

afterEach(cleanup);

test("every screen renders backend data without errors", async () => {
  const called = new Set<string>();
  mockIPC((cmd) => {
    called.add(cmd);
    if (!(cmd in replies)) throw `unexpected command ${cmd}`;
    return replies[cmd];
  });
  render(<App />);
  for (const page of PAGES) {
    fireEvent.click(screen.getByRole("button", { name: page }));
    await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
    expect(screen.queryByRole("alert")).toBeNull();
  }
  for (const cmd of ["overview", "list_tweaks", "list_games", "processes", "history"])
    expect(called).toContain(cmd);
});

test("nothing is applied until the user confirms", async () => {
  const called: string[] = [];
  mockIPC((cmd) => {
    called.push(cmd);
    return cmd === "apply_tweaks" ? [] : replies[cmd];
  });
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Optimizations" }));
  await screen.findByText("Turn off mouse acceleration");
  const apply = () => screen.getAllByRole("button", { name: "Apply" }).at(-1)!;
  fireEvent.click(apply());
  fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull());
  expect(called).not.toContain("apply_tweaks");
  fireEvent.click(apply());
  fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));
  await waitFor(() => expect(called).toContain("apply_tweaks"));
});
