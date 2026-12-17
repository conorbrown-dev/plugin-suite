# Conor's REAPER plugin suite

Personal plugins for REAPER, built in Rust with nih-plug. Not for resale.

| Folder | What it holds |
| --- | --- |
| `plugins/bus-comp` | **Bus Comp**, the first plugin: a glue compressor in the style of the classic console bus compressor |
| `crates/suite-dsp` | Sound parts shared by every plugin: filters, smoothing, oversampling, saturation, delay. The tape saturator will reuse most of these |
| `crates/suite-ui` | The shared look: orange-on-charcoal theme, title bar and meters |
| `jsfx/bus-comp-sketch.jsfx` | A REAPER-only copy of Bus Comp's sound, quick to tweak by ear |
| `xtask` | The helper that packs a plugin into files REAPER can load |

---

## Bus Comp: what it does, in plain words

A bus compressor sits on a group of tracks (your drum bus, bass bus or the
whole mix) and gently turns the group down a little whenever it gets loud,
then lets it back up when it gets quieter. Because every track in the group
is pushed and pulled together, they start to move as one: that is the "glue".

Inside, each moment of audio goes through the same few steps.

0. **Input.** First the whole signal is turned up or down by the Input knob,
   so it arrives at the level the settings expect.
1. **Listen.** The plugin looks at how loud the left and right channels are
   right now and takes the louder of the two. Both sides are always turned
   down by the same amount, so the stereo picture never leans to one side.
2. **Decide.** It compares that loudness with the Threshold. Below the
   threshold it does nothing. Above it, it works out how much to turn down,
   using the Ratio. Near the threshold the change is eased in gently rather
   than switching on suddenly, which keeps it smooth on a mix.
3. **Smooth.** Turning the volume down instantly would sound gritty, so the
   plugin moves towards the new amount at the speed set by Attack, and comes
   back up at the speed set by Release.
4. **Turn down, then back up.** The audio is turned down by that amount.
   Then Makeup raises the whole result so it is about as loud as before.
5. **Colour.** A small amount of gentle analog-style saturation adds warmth
   and a little density.
6. **Mix.** Finally the processed sound is blended with the untouched sound.

### The controls

- **Input** (-24 to +12 dB, starts at 0). Turns the whole bus up or down
  before the compressor hears it, so the IN meter reads the level after this
  knob. Use it when IN keeps going red: turn Input down until IN peaks around
  -6 dB on the loudest parts. It also turns the sound coming out down by the
  same amount, so bring the level back with Makeup or the bus fader. Presets
  leave Input where you set it, because it depends on how loud your tracks
  are, not on the style.
- **Threshold** (-40 to 0 dB, starts at -12). How loud the group has to get
  before the compressor starts working. Lower it and more of the music gets
  squeezed. Watch the GR meter: on a bus, 1 to 4 dB of movement on the loud
  hits is the usual sweet spot.
- **Ratio** (1.5:1, 2:1, 4:1, 10:1, starts at 4:1). How hard it pushes back
  once you are over the threshold. 1.5:1 and 2:1 are gentle and transparent,
  4:1 is the classic glue setting, 10:1 is heavy and near limiting.
- **Attack** (0.1 to 30 ms, starts at 10 ms). How quickly it reacts. A slow
  attack (10 or 30 ms) lets the front of each drum hit or bass pick through
  before it clamps down, so things sound punchier. A fast attack catches the
  front and smooths it, which sounds thicker and flatter.
- **Release** (0.1 to 1.2 s, or Auto, starts at Auto). How quickly it lets go.
  Too fast and you hear the level wobble; too slow and the group stays
  squashed. **Auto** lets go quickly after a short spike but slowly after a
  long loud stretch, so it adapts to the music. It is the safe default.
- **Makeup** (0 to 20 dB). Turns the result back up after compression so you
  can compare fairly. Match the OUT meter to the IN meter when you A/B it.
- **Mix** (0 to 100%, starts at 100%). Blends compressed with uncompressed.
  Around 40 to 60% gives "New York" style parallel compression: the body of
  the squashed sound with the life of the dry one. The dry sound is delayed
  to match the processed sound exactly, so blending never causes hollow or
  phasey tones.
- **SC High-Pass** (Off, or 20 to 500 Hz). Stops the compressor from
  *hearing* the lowest notes, without filtering what you hear. On a mix or
  drum bus, 60 to 120 Hz stops the kick or bass from pumping everything else.
  On your bass bus, leave it low or off so the bass still drives it.
- **Colour** (0 to 100%, starts at 20%). Amount of warm saturation. It reacts
  to level, so quiet parts stay clean and loud parts thicken. At 0% the
  plugin adds no colour at all.
- **Oversampling** (Off, 2x, 4x, starts at 2x). Runs the inside of the
  plugin at a higher rate so fast attacks and the Colour stage don't create
  harsh, out-of-tune edges in the top end. 2x is a good default; 4x is
  cleaner but uses more CPU; Off has no delay at all. The plugin tells REAPER
  how much delay oversampling adds, and REAPER lines everything up for you.

### The meters

- **IN**: how loud the signal is after the Input knob, which is what the
  compressor actually hears. It turns red above -0.5 dB.
- **GR**: how much the compressor is turning down right now (gain reduction).
- **OUT**: how loud it is going out.

### Presets

Click **Presets** at the top of the window to load one. The line beside it
says which preset the controls match, or "Your own settings" once you change
anything. Loading a preset moves the controls just as if you had dragged
them, so REAPER can undo it.

All three are made for your bass bus (clean and grind tracks feeding one
bus) and expect IN to peak around -6 dB. Set that first with the Input knob:
play the loudest part of the song and turn Input down until IN stops going
red and its number hovers around -6. Then load a preset, nudge Threshold
until GR reads the target below on the loudest notes, and set Makeup so OUT
sounds as loud as it did before. Loading a preset never moves Input.

- **Djent bass** (Meshuggah-level): Ratio 10:1, Attack 1 ms, Release 0.1 s,
  Threshold -30 dB, Makeup 12 dB, Colour 60%, Oversampling 4x. Aim for 10 to
  16 dB of GR. Every note comes out at the same level, so low chugs stay
  solid and the grind stays in your face. The fast attack clamps the pick
  attack, the fast release lets go between chugs, and heavy Colour adds
  growl. 4x oversampling keeps that harder Colour from going fizzy.
- **Prog metal bass** (Haken, Dream Theater): Ratio 4:1, Attack 10 ms,
  Release Auto, Threshold -20 dB, Makeup 3.5 dB, Colour 30%. Aim for 3 to 5
  dB of GR. The front of each note gets through before the compressor reacts,
  so fast runs and tapped lines stay clear and keep their dynamics, while
  Auto release copes with both busy passages and long held notes.
- **Pop punk bass** (Blink-182, Pennywise, The Story So Far): Ratio 4:1,
  Attack 3 ms, Release 0.1 s, Threshold -24 dB, Makeup 5 dB, Colour 45%.
  Aim for 6 to 9 dB of GR. The quick release lets the level breathe with fast
  eighth notes, which gives that driving, pushing feel, and the extra Colour
  thickens a picked bass so it holds up under loud guitars.
- **Default** puts everything back to the plugin's starting settings.

SC High-Pass stays off in all three, because on a bass bus the low end is
exactly what should drive the compressor.

### A starting point for your bass bus

Ratio 2:1, Attack 30 ms, Release Auto, Threshold until GR shows 2 to 3 dB on
the loudest notes, SC High-Pass Off, Colour 20 to 30%, Mix 100%, then Makeup
until OUT matches IN.

---

## Installing on Windows (MIRIAM)

1. Unzip `bus-comp-windows.zip`. Inside are `Bus Comp.clap` and a folder
   named `Bus Comp.vst3`.
2. Copy `Bus Comp.clap` into `C:\Program Files\Common Files\CLAP`. Create the
   `CLAP` folder if it isn't there.
3. Copy the whole `Bus Comp.vst3` folder into
   `C:\Program Files\Common Files\VST3`.
   You only need one of the two; CLAP is the better fit for REAPER.
4. In REAPER open **Options > Preferences > Plug-ins > CLAP** (or **VST**)
   and click **Re-scan**. On the VST page, use **Clear cache/re-scan** if
   it doesn't show up.
5. Add it to a track: FX button, search "Bus Comp". It appears under the
   vendor name "orangecastle".

Windows may warn that the file is from an unknown publisher, because it
isn't code-signed. That's expected for a plugin you built yourself.

### The JSFX sketch

Copy `jsfx/bus-comp-sketch.jsfx` into REAPER's Effects folder (in REAPER:
**Options > Show REAPER resource path**, then open `Effects`), then in the FX
browser press F5. It sounds the same as Bus Comp, minus oversampling, and you
can change it live in REAPER's code editor to try ideas before they go into
the real plugin.

---

## Building it yourself

You need Rust from https://rustup.rs.

```
cargo test --workspace --release        # run all the checks
cargo xtask bundle bus_comp --release   # build; files land in target/bundled
```

On a Mac, `cargo xtask bundle-universal bus_comp --release` makes one file
that works on both Apple Silicon and Intel.

Pushing to GitHub runs `.github/workflows/build.yml`, which runs the checks
and builds the Windows and macOS files for you. Download them from the run's
**Artifacts** section.

To hear a change without opening REAPER, run a WAV through the engine:

```
cargo run -p bus_comp --release --example render -- in.wav out.wav threshold=-18 ratio=2 attack=30 release=auto makeup=3
cargo run -p bus_comp --release --example render -- in.wav out.wav preset=djent threshold=-26
```

A preset loads first, and any setting after it changes just that control.

---

## Licence notes

The VST3 version uses the VST3 bindings, which are GPLv3. That is fine for
personal use; it would only matter if you ever gave the plugin away or sold
it. The CLAP version has no such condition.
