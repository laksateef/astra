// An icon in the notification area, spoken directly over D-Bus with the
// StatusNotifierItem protocol (KDE Plasma, and any panel that supports it).

import { RING_SIZES, ringPixels } from "./tray-ring.mjs";

const WATCHER = "org.kde.StatusNotifierWatcher";
const OBJECT_PATH = "/StatusNotifierItem";
const CONNECT_TIMEOUT = 5_000;

/** Opens the progress icon. Rejects when there is no notification area. */
export async function openTrayIcon(title, id = "build-progress") {
  const { default: dbus } = await import("@particle/dbus-next");
  const { Interface } = dbus.interface;

  const ring = (percent) => RING_SIZES.map((size) => [size, size, ringPixels(size, percent)]);
  const state = { percent: 0, label: "", pixmap: ring(0) };

  class Item extends Interface {
    get Category() { return "ApplicationStatus"; }
    get Id() { return id; }
    get Title() { return title; }
    get Status() { return "Active"; }
    get WindowId() { return 0; }
    get IconName() { return ""; }
    get IconPixmap() { return state.pixmap; }
    get ToolTip() { return ["", [], `${title} : ${state.percent} %`, state.label]; }
    get ItemIsMenu() { return false; }
    // Clicks have nothing to do, but the panel expects the methods to exist.
    Activate() {}
    SecondaryActivate() {}
    ContextMenu() {}
    Scroll() {}
    NewIcon() {}
    NewToolTip() {}
  }
  const read = (signature) => ({ signature, access: "read" });
  const click = { inSignature: "ii", outSignature: "" };
  Item.configureMembers({
    properties: {
      Category: read("s"),
      Id: read("s"),
      Title: read("s"),
      Status: read("s"),
      WindowId: read("i"),
      IconName: read("s"),
      IconPixmap: read("a(iiay)"),
      ToolTip: read("(sa(iiay)ss)"),
      ItemIsMenu: read("b"),
    },
    methods: {
      Activate: click,
      SecondaryActivate: click,
      ContextMenu: click,
      Scroll: { inSignature: "is", outSignature: "" },
    },
    signals: { NewIcon: { signature: "" }, NewToolTip: { signature: "" } },
  });

  const bus = dbus.sessionBus();
  const item = new Item("org.kde.StatusNotifierItem");
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    bus.disconnect(); // The panel removes the icon when its owner leaves the bus.
  };

  let timer;
  try {
    await Promise.race([
      new Promise((_, reject) => {
        // Stays attached: a bus lost during the build must not stop it.
        bus.on("error", (error) => {
          closed = true;
          reject(error);
        });
        timer = setTimeout(() => reject(new Error("D-Bus ne répond pas")), CONNECT_TIMEOUT);
      }),
      (async () => {
        const name = `org.kde.StatusNotifierItem-${process.pid}-1`;
        bus.export(OBJECT_PATH, item);
        await bus.requestName(name, 0);
        await bus.call(
          new dbus.Message({
            destination: WATCHER,
            path: "/StatusNotifierWatcher",
            interface: WATCHER,
            member: "RegisterStatusNotifierItem",
            signature: "s",
            body: [name],
          }),
        );
      })(),
    ]);
  } catch (error) {
    close();
    throw error;
  } finally {
    clearTimeout(timer);
  }

  return {
    update(percent, label) {
      if (closed) return;
      const moved = percent !== state.percent;
      if (!moved && label === state.label) return;
      state.percent = percent;
      state.label = label;
      if (moved) {
        state.pixmap = ring(percent);
        item.NewIcon();
      }
      item.NewToolTip();
    },
    close,
  };
}
