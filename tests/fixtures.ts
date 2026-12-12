// Sample backend replies for tests and screenshots. Never bundled into the app.
export const replies: Record<string, unknown> = {
  overview: {
    cpu: "Sample CPU",
    cores: 8,
    threads: 16,
    ram: 17179869184,
    os: "Windows 11",
    build: 22631,
    arch: "x86_64",
    disks: [{ mount: "C:\\", kind: "SSD", total: 1e12, free: 4e11 }],
    battery: false,
    admin: false,
    powerPlan: "381b4222-f694-41f0-9685-ff5bb260df2e",
    version: "0.1.0",
    interrupted: [],
    recommended: { preset: "gaming", reason: "Desktop with enough RAM and cores" },
  },
  usage: { cpu: 23, ramUsed: 8e9, ramTotal: 16e9 },
  gpu_usage: 41,
  gpus: [{ name: "Sample GPU", driver: "1.0", memory: 8589934592 }],
  adapters: [
    {
      name: "Ethernet",
      description: "Sample adapter",
      status: "Up",
      speed: "1 Gbps",
      guid: "g",
      gateway: "192.168.1.1",
      dns: ["192.168.1.1"],
    },
  ],
  list_tweaks: [
    {
      id: "game_mode",
      title: "Turn on Game Mode",
      description: "Windows gives the foreground game priority.",
      category: "Gaming",
      admin: false,
      reboot: false,
      state: "on",
      undo: 1,
      changes: [],
    },
    {
      id: "mouse_accel",
      title: "Turn off mouse acceleration",
      description: "Pointer distance follows hand distance.",
      category: "Input",
      admin: false,
      reboot: false,
      state: "off",
      changes: [
        {
          target: { Reg: { hive: "Hkcu", path: "Control Panel\\Mouse", name: "MouseSpeed" } },
          before: { Str: "1" },
          after: { Str: "0" },
        },
      ],
    },
  ],
  presets: [
    {
      id: "gaming",
      title: "Gaming",
      description: "Balanced, plus no background recording.",
      tweaks: ["game_mode", "mouse_accel"],
    },
  ],
  get_setting: null,
  list_games: [
    {
      name: "Counter-Strike 2",
      source: "Steam",
      dir: "D:\\cs2",
      exe: "D:\\cs2\\cs2.exe",
      launch: "steam://rungameid/730",
    },
  ],
  startup_apps: [
    {
      name: "SampleUpdater",
      command: "C:\\Tools\\updater.exe --silent",
      enabled: false,
      machine: false,
      approval: {
        Reg: { hive: "Hkcu", path: "Software\\Microsoft\\Windows\\CurrentVersion\\Run", name: "SampleUpdater" },
      },
      undo: 7,
    },
  ],
  startup_folder_apps: [
    {
      name: "SampleGame.lnk",
      path: "C:\\Users\\test\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\SampleGame.lnk",
      size: 712,
      machine: false,
      toggleable: true,
      enabled: true,
      undo: null,
    },
  ],
  processes: [{ pid: 4100, name: "game.exe", cpu: 12.5, memory: 2147483648, started: 1, protected: false }],
  bench_list: [],
  history: [
    { id: 1, at: 1700000000, key: "game_mode", title: "Turn on Game Mode", status: "applied", changes: [] },
  ],
  logs: [[1700000000, "Applied: Turn on Game Mode"]],
};
