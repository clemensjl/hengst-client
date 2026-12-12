import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { InstancesView } from "@/features/instances/InstancesView";
import { initI18n } from "@/i18n";
import { useApp } from "@/stores/app";
import { watchAnnouncements } from "@/test/liveRegion";
import { deferred, err, instance, server, serversBackend, status } from "@/test/serversBackend";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));

const app = useApp.getState();
beforeEach(() => {
  initI18n("en", "en-US");
  useApp.setState(app, true);
  vi.mocked(toast).mockClear();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  cleanup();
  clearMocks();
  await new Promise((r) => setTimeout(r, 30));
});

const HOME = server("Home", "home.example:25565");
const MINI = server("Mini", "mini.example");
const BROKEN = server("Broken", "bad host", false);
const PNG = "data:image/png;base64,iVBORw0KGgo=";
/** A name as the UI interpolates it: in a first-strong isolate. */
const iso = (name: string) => `\u{2068}${name}\u{2069}`;

async function show(
  favorites = [HOME],
  list = [MINI, BROKEN],
  setup?: (b: ReturnType<typeof serversBackend>) => void,
) {
  const b = serversBackend(
    [
      instance("alpha", { name: "Alpha", selected: true }),
      instance("bad", { name: "Bad", status: "broken", game: "" }),
    ],
    favorites,
    list,
  );
  setup?.(b);
  render(
    <TooltipProvider delay={0}>
      <InstancesView />
    </TooltipProvider>,
  );
  await waitFor(() => expect(useApp.getState().instances.status).toBe("ready"));
  return b;
}

const openMenu = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name: `Actions for ${name}` }));
  return screen.findByRole("menu");
};

async function openServers() {
  const menu = await openMenu("Alpha");
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Servers…" }));
  return screen.findByRole("dialog");
}

const dialog = () => screen.getByRole("dialog");
const group = (name: string) => within(dialog()).getByRole("list", { name });
const favorites = () => group("Favorites");
const instanceList = () => group("This instance's servers");
const row = (list: HTMLElement, name: string) =>
  within(list)
    .getAllByRole("listitem")
    .find((li) => within(li).queryByText(name) !== null)!;
const button = (name: string, root: HTMLElement = dialog()) =>
  within(root).getByRole("button", { name });

describe("Servers entry", () => {
  it("sits in the row menu after Crash cause, for readable instances only", async () => {
    await show();
    const menu = await openMenu("Alpha");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["Open folder", "Backups…", "Crash cause…", "Servers…", "Delete"]);
    fireEvent.keyDown(menu, { key: "Escape" });
    const broken = await openMenu("Bad");
    expect(within(broken).queryByRole("menuitem", { name: "Servers…" })).toBeNull();
  });
});

describe("Servers dialog", () => {
  it("shows the favorites and the instance's servers, and pings the usable ones once on open", async () => {
    const b = await show();
    const d = await openServers();
    expect(within(d).getByRole("heading", { name: `Servers for ${iso("Alpha")}` })).toBeTruthy();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    expect(b.of("servers_list")).toEqual([{ instance: "alpha" }]);
    // Favorites first, the unusable address is never sent.
    expect(b.rounds[0].addresses).toEqual(["home.example:25565", "mini.example"]);
    expect(b.of("servers_ping")[0].instance).toBe("alpha");
    expect(within(row(favorites(), "Home")).getByText("Querying…")).toBeTruthy();
    expect(within(row(favorites(), "Home")).getByText("home.example:25565")).toBeTruthy();
    const broken = row(instanceList(), "Broken");
    expect(within(broken).getByText("This address cannot be used")).toBeTruthy();
    expect(within(broken).queryByRole("button", { name: /Join/ })).toBeNull();
    // No primary button: every row has its own Join.
    expect(d.querySelector('[data-variant="primary"]')).toBeNull();
    expect(button("Join Home").getAttribute("data-variant")).toBe("secondary");
    expect(button("Refresh").getAttribute("data-variant")).toBe("secondary");
    await new Promise((r) => setTimeout(r, 50));
    expect(b.rounds).toHaveLength(1);
  });

  it("shows what a server said as plain text, its favicon only as a PNG data URL", async () => {
    const b = await show([HOME, MINI], []);
    await openServers();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    act(() => {
      b.emit({
        event: "answered",
        data: {
          address: "home.example:25565",
          status: status({
            motd: ["\xa7aWelcome <b>home</b>", "second line", "third line"],
            players: ["Mira_K", "Tobi"],
            online: 6,
            max: 20,
            favicon: PNG,
          }),
        },
      });
      b.emit({
        event: "answered",
        data: {
          address: "mini.example",
          status: status({ favicon: "data:image/svg+xml;base64,PHN2Zz4=", motd: [] }),
        },
      });
    });
    const home = row(favorites(), "Home");
    expect(within(home).getByText("Welcome <b>home</b>")).toBeTruthy();
    expect(within(home).getByText("second line")).toBeTruthy();
    expect(within(home).queryByText("third line")).toBeNull();
    expect(home.querySelector("b")).toBeNull();
    expect(within(home).getByText("42 ms")).toBeTruthy();
    expect(within(home).getByText("6/20")).toBeTruthy();
    expect(within(home).getByText("1.21.11")).toBeTruthy();
    expect(within(home).getByText("Mira_K, Tobi and 4 more")).toBeTruthy();
    expect(home.querySelector("img")?.getAttribute("src")).toBe(PNG);
    expect(row(favorites(), "Mini").querySelector("img")).toBeNull();
  });

  it("names why a server did not answer", async () => {
    const b = await show([HOME, MINI, server("Far", "far.example")], []);
    await openServers();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    act(() => {
      b.emit({
        event: "failed",
        data: { address: "home.example:25565", error: err("serverUnreachable") },
      });
      b.emit({ event: "failed", data: { address: "mini.example", error: err("serverTimeout") } });
      b.emit({
        event: "failed",
        data: { address: "far.example", error: err("serverAnswerInvalid") },
      });
    });
    expect(within(row(favorites(), "Home")).getByText("Not reachable")).toBeTruthy();
    expect(within(row(favorites(), "Mini")).getByText("No answer in time")).toBeTruthy();
    expect(within(row(favorites(), "Far")).getByText("Answer not readable")).toBeTruthy();
  });

  it("pings the first 40 on open, the rest on Query more, and never two rounds at once", async () => {
    const many = Array.from({ length: 45 }, (_, i) => server(`S${i}`, `s${i}.example`));
    const b = await show([], many);
    const announce = watchAnnouncements();
    await openServers();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    expect(b.rounds[0].addresses).toHaveLength(40);
    // While the round runs, neither Refresh nor Query more starts another.
    fireEvent.click(button("Refresh"));
    fireEvent.click(button("Query more"));
    expect(b.count("servers_ping")).toBe(1);
    act(() => b.finish(0));
    await waitFor(() => expect(announce.announced().join(" ")).toMatch(/40 of 40 answered/));
    fireEvent.click(button("Query more"));
    await waitFor(() => expect(b.rounds).toHaveLength(2));
    expect(b.rounds[1].addresses).toEqual([
      "s40.example",
      "s41.example",
      "s42.example",
      "s43.example",
      "s44.example",
    ]);
    act(() => b.finish(1));
    await waitFor(() =>
      expect(within(dialog()).queryByRole("button", { name: "Query more" })).toBeNull(),
    );
    announce.stop();
  });

  it("pings again on Refresh after a round ended, with the lists read anew", async () => {
    const b = await show();
    await openServers();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    act(() => b.finish(0));
    fireEvent.click(button("Refresh"));
    await waitFor(() => expect(b.rounds).toHaveLength(2));
    expect(b.count("servers_list")).toBe(2);
    expect(within(row(favorites(), "Home")).getByText("Querying…")).toBeTruthy();
  });

  it("cancels a running round when the dialog closes", async () => {
    const b = await show();
    await openServers();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    fireEvent.click(within(dialog()).getAllByRole("button", { name: "Close" })[0]);
    await waitFor(() => expect(b.of("servers_ping_cancel")).toEqual([{ op: 100 }]));
  });

  it("says there is no server yet when both lists are empty, and pings nothing", async () => {
    const b = await show([], []);
    const d = await openServers();
    expect(await within(d).findByText("No servers yet")).toBeTruthy();
    await new Promise((r) => setTimeout(r, 50));
    expect(b.count("servers_ping")).toBe(0);
  });

  it("shows a server list that cannot be read in its group; favorites stay usable", async () => {
    const b = await show([HOME], [], (b) => {
      b.listFails = err("serverListInvalid");
    });
    const d = await openServers();
    expect(await within(d).findByText("The server list cannot be read")).toBeTruthy();
    await waitFor(() => expect(b.rounds).toHaveLength(1));
    expect(b.rounds[0].addresses).toEqual(["home.example:25565"]);
    expect(button("Join Home")).toBeTruthy();
    b.listFails = null;
    b.list = [MINI];
    fireEvent.click(button("Try again"));
    await waitFor(() => expect(row(instanceList(), "Mini")).toBeTruthy());
  });

  it("adds a favorite: checks the fields on leaving them, shows the address refusal at its field, adds once", async () => {
    const b = await show([], [MINI]);
    await openServers();
    const name = within(dialog()).getByLabelText("Name");
    const address = within(dialog()).getByLabelText("Address");
    fireEvent.focus(name);
    fireEvent.blur(name);
    expect(within(dialog()).getByText("Give the server a name.")).toBeTruthy();
    fireEvent.change(name, { target: { value: "My server" } });
    expect(within(dialog()).queryByText("Give the server a name.")).toBeNull();
    fireEvent.change(address, { target: { value: "bad host" } });
    b.add = () => {
      throw err("serverAddressInvalid");
    };
    fireEvent.click(button("Add to favorites"));
    expect(await within(dialog()).findByText(/not a server address/)).toBeTruthy();
    expect(address.getAttribute("aria-invalid")).toBe("true");
    expect((name as HTMLInputElement).value).toBe("My server");
    b.add = (n, a) => server(n, a);
    const gate = deferred();
    b.addGate = gate.promise;
    fireEvent.change(address, { target: { value: "play.example" } });
    fireEvent.click(button("Add to favorites"));
    fireEvent.click(button("Adding…"));
    await act(async () => gate.resolve());
    await waitFor(() => expect(row(favorites(), "My server")).toBeTruthy());
    expect(b.of("server_favorite_add")).toEqual([
      { name: "My server", address: "bad host" },
      { name: "My server", address: "play.example" },
    ]);
    expect((name as HTMLInputElement).value).toBe("");
    // Added, not contacted.
    expect(b.rounds.flatMap((r) => r.addresses)).not.toContain("play.example");
  });

  it("removes a favorite only after its question, with Keep focused first", async () => {
    const b = await show([HOME], []);
    await openServers();
    fireEvent.click(button("Remove Home from favorites"));
    const confirm = await screen.findByRole("alertdialog");
    expect(
      within(confirm).getByRole("heading", { name: `Remove ${iso("Home")} from favorites?` }),
    ).toBeTruthy();
    expect(within(confirm).getByText(/server lists of your instances stay/)).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(button("Keep", confirm)));
    fireEvent.click(button("Remove", confirm));
    await waitFor(() =>
      expect(b.of("server_favorite_remove")).toEqual([{ address: "home.example:25565" }]),
    );
    await waitFor(() => expect(within(dialog()).queryByText("Home")).toBeNull());
  });

  it("adds an instance server to the favorites", async () => {
    const b = await show([], [MINI]);
    await openServers();
    fireEvent.click(await within(dialog()).findByRole("button", { name: "Add Mini to favorites" }));
    await waitFor(() =>
      expect(b.of("server_favorite_add")).toEqual([{ name: "Mini", address: "mini.example" }]),
    );
    await waitFor(() => expect(row(favorites(), "Mini")).toBeTruthy());
  });

  it("joins through the normal start, then closes and goes to the start page", async () => {
    const b = await show();
    await openServers();
    fireEvent.click(await within(dialog()).findByRole("button", { name: "Join Mini" }));
    await waitFor(() =>
      expect(b.of("play_join")).toEqual([
        expect.objectContaining({ instanceId: "alpha", address: "mini.example" }),
      ]),
    );
    await waitFor(() => expect(useApp.getState().view).toBe("play"));
  });

  it("explains a join the game version cannot do, and stays", async () => {
    useApp.setState({ view: "instances" });
    await show([HOME], [], (b) => {
      b.joinFails = err("joinUnsupported", { game: "b1.7.3" });
    });
    await openServers();
    fireEvent.click(await within(dialog()).findByRole("button", { name: "Join Home" }));
    expect(await within(dialog()).findByText(/b1\.7\.3/)).toBeTruthy();
    expect(useApp.getState().view).toBe("instances");
    expect(useApp.getState().launchError).toBeNull();
  });

  it("keeps Join inert with its reason while a game runs", async () => {
    const b = await show();
    useApp.setState({ activeInstance: "other" });
    await openServers();
    const join = await within(dialog()).findByRole("button", { name: "Join Home" });
    expect(join.getAttribute("aria-disabled")).toBe("true");
    expect(within(dialog()).getByText(/A game is running/)).toBeTruthy();
    fireEvent.click(join);
    await new Promise((r) => setTimeout(r, 30));
    expect(b.count("play_join")).toBe(0);
  });

  it("holds a skeleton while the lists load", async () => {
    const gate = deferred();
    await show([], [], (b) => {
      b.listGate = gate.promise;
    });
    const d = await openServers();
    await waitFor(() => expect(d.querySelector('[data-slot="skeleton-row"]')).not.toBeNull(), {
      timeout: 1000,
    });
    await act(async () => gate.resolve());
  });
});
