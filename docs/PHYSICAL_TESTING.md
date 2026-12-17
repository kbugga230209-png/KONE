# Physical Windows testing

CI runs on a clean Windows VM with no gaming GPU. This is the checklist a human with a real
PC must run — nothing here has been executed by the project's agents. Record results (date,
hardware, numbers, anything surprising) in `DEVELOPMENT_STATUS.md`.

## Hardware matrix

| Class | Example | Why |
|---|---|---|
| Low-end Intel integrated | Iris Xe on a thin laptop, or older HD 620 | The "low-end PC" preset target; most likely to show gains and most likely to thermal-throttle |
| AMD integrated | Radeon 780M / 680M (Ryzen 6000/7000) | Different driver stack; HAGS support differs from Intel |
| Dedicated GPU | Any discrete NVIDIA/AMD/Intel Arc | Where HAGS and the GPU preference actually matter |

One machine per class is enough. Note driver versions — they change results.

## Measurements — take each separately, never blended

1. **FPS and frame-time consistency (Performance Lab)**
   - Install PresentMon (the app imports its CSV; capture is not bundled).
   - Same scene, same settings, same minute of gameplay: capture **before** applying KONE
     presets, then **after**. Two runs each, discard the first run as warm-up.
   - Record: average FPS, 1% low, 0.1% low, and frame-time consistency — the share of frames
     over 16.7 ms (or over 2× the median frame time) before vs after. Consistency matters
     more than a higher average: a smoother frame time beats +3 FPS with stutters.
   - Also note thermal state (a throttled laptop lies).

2. **Input latency (separate from FPS)**
   - Not measurable in-app today. Use a mouse with a polling-rate test (the app's Input page
     shows the report rate) plus a camera/phone slow-motion comparison of click-to-photon on
     the same desktop before and after, or a tool like NVIDIA LDAT / mouse tester software.
   - Record: report rate (Hz) before/after any Input tweaks, and click-to-photon if captured.

3. **Network latency (separate again)**
   - Network page: run **Ping and packet loss** (ICMP) against the same host before and
     after, and **Connection diagnostics** (router / internet / name lookup — DNS is a
     different layer and is reported separately on purpose).
   - Record: avg, jitter, loss for ICMP; lookup times for DNS. DNS changes must never be
     presented as ping improvements.

4. **What to apply**
   - The recommended preset for the machine, then the Gaming preset, each against the same
     baseline. Note which individual tweaks were on (the Restore Center lists them).

## Procedure rules

- Baseline first, then KONE, then undo (Restore Center → Undo all) and confirm the machine
  returns to baseline before the next machine-class run.
- One variable at a time: same game version, same drivers, same power plan between runs.
- No result may be reported unless it was actually measured on the machine; CI numbers are
  build verification only, never performance evidence.
