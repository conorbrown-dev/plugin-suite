//! A tiny stand-in for REAPER: loads the finished `Bus Comp.clap` file the way
//! a host does, runs audio through it, changes a control mid-stream, and saves
//! and reloads its settings. If this passes, the plugin file itself works, not
//! just the sound code inside it.
//!
//! Run: cargo run -p bus_comp --release --example clap_host_check -- "target/bundled/Bus Comp.clap"

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::*;
use clap_sys::ext::params::{clap_param_info, clap_plugin_params, CLAP_EXT_PARAMS};
use clap_sys::ext::state::{clap_plugin_state, CLAP_EXT_STATE};
use clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use clap_sys::host::clap_host;
use clap_sys::plugin::clap_plugin;
use clap_sys::process::clap_process;
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;
use std::ffi::{c_void, CStr, CString};
use std::ptr::null;

unsafe extern "C" fn host_get_extension(_: *const clap_host, _: *const std::ffi::c_char) -> *const c_void {
    null()
}
unsafe extern "C" fn host_noop(_: *const clap_host) {}

struct EventList {
    events: Vec<clap_event_param_value>,
}
unsafe extern "C" fn in_size(list: *const clap_input_events) -> u32 {
    let list = &*((*list).ctx as *const EventList);
    list.events.len() as u32
}
unsafe extern "C" fn in_get(list: *const clap_input_events, i: u32) -> *const clap_event_header {
    let list = &*((*list).ctx as *const EventList);
    &list.events[i as usize].header
}
unsafe extern "C" fn out_push(_: *const clap_output_events, _: *const clap_event_header) -> bool {
    true
}

unsafe extern "C" fn write_stream(s: *const clap_ostream, buf: *const c_void, size: u64) -> i64 {
    let out = &mut *((*s).ctx as *mut Vec<u8>);
    out.extend_from_slice(std::slice::from_raw_parts(buf as *const u8, size as usize));
    size as i64
}
struct Reader {
    data: Vec<u8>,
    pos: usize,
}
unsafe extern "C" fn read_stream(s: *const clap_istream, buf: *mut c_void, size: u64) -> i64 {
    let r = &mut *((*s).ctx as *mut Reader);
    let n = (size as usize).min(r.data.len() - r.pos);
    std::ptr::copy_nonoverlapping(r.data[r.pos..].as_ptr(), buf as *mut u8, n);
    r.pos += n;
    n as i64
}

fn cstr(chars: &[std::ffi::c_char]) -> String {
    unsafe { CStr::from_ptr(chars.as_ptr()).to_string_lossy().into_owned() }
}

/// Run `seconds` of a -6 dBFS 100 Hz sine through the plugin, return the output peak in dBFS
/// over the last half second.
unsafe fn run(plugin: *const clap_plugin, seconds: f32, events: &mut EventList, phase: &mut usize) -> f32 {
    const BLOCK: usize = 512;
    let sr = 48_000.0f32;
    let blocks = (seconds * sr) as usize / BLOCK;
    let mut peak = 0.0f32;
    for b in 0..blocks {
        let mut inl = vec![0.0f32; BLOCK];
        for (i, s) in inl.iter_mut().enumerate() {
            *s = 0.5 * (2.0 * std::f32::consts::PI * 100.0 * (*phase + i) as f32 / sr).sin();
        }
        *phase += BLOCK;
        let mut inr = inl.clone();
        let mut outl = vec![0.0f32; BLOCK];
        let mut outr = vec![0.0f32; BLOCK];
        let mut in_ptrs = [inl.as_mut_ptr(), inr.as_mut_ptr()];
        let mut out_ptrs = [outl.as_mut_ptr(), outr.as_mut_ptr()];
        let input = clap_audio_buffer { data32: in_ptrs.as_mut_ptr(), data64: std::ptr::null_mut(), channel_count: 2, latency: 0, constant_mask: 0 };
        let mut output = clap_audio_buffer { data32: out_ptrs.as_mut_ptr(), data64: std::ptr::null_mut(), channel_count: 2, latency: 0, constant_mask: 0 };
        let in_events = clap_input_events { ctx: events as *mut EventList as *mut c_void, size: Some(in_size), get: Some(in_get) };
        let out_events = clap_output_events { ctx: std::ptr::null_mut(), try_push: Some(out_push) };
        let process = clap_process {
            steady_time: -1,
            frames_count: BLOCK as u32,
            transport: null(),
            audio_inputs: &input,
            audio_outputs: &mut output,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: &in_events,
            out_events: &out_events,
        };
        let status = ((*plugin).process.unwrap())(plugin, &process);
        assert!(status >= 0, "process returned an error");
        events.events.clear();
        for s in outl.iter().chain(outr.iter()) {
            assert!(s.is_finite(), "output must be a real number");
        }
        if b * BLOCK >= ((seconds - 0.5) * sr) as usize {
            peak = outl.iter().chain(outr.iter()).fold(peak, |m, v| m.max(v.abs()));
        }
    }
    20.0 * peak.log10()
}

fn main() {
    let path = std::env::args().nth(1).expect("pass the path to Bus Comp.clap");
    unsafe {
        let lib = libloading::Library::new(&path).expect("load plugin file");
        let entry: libloading::Symbol<*const clap_plugin_entry> = lib.get(b"clap_entry\0").expect("find clap_entry");
        let entry = &**entry;
        let cpath = CString::new(path.clone()).unwrap();
        assert!((entry.init.unwrap())(cpath.as_ptr()), "entry init");

        let factory = (entry.get_factory.unwrap())(CLAP_PLUGIN_FACTORY_ID.as_ptr()) as *const clap_plugin_factory;
        assert!(!factory.is_null(), "plugin factory");
        let count = ((*factory).get_plugin_count.unwrap())(factory);
        assert_eq!(count, 1);
        let desc = ((*factory).get_plugin_descriptor.unwrap())(factory, 0);
        let id = CStr::from_ptr((*desc).id);
        println!("Found plugin: {} ({})", CStr::from_ptr((*desc).name).to_string_lossy(), id.to_string_lossy());

        let host_name = CString::new("host-check").unwrap();
        let host = clap_host {
            clap_version: CLAP_VERSION,
            host_data: std::ptr::null_mut(),
            name: host_name.as_ptr(),
            vendor: host_name.as_ptr(),
            url: host_name.as_ptr(),
            version: host_name.as_ptr(),
            get_extension: Some(host_get_extension),
            request_restart: Some(host_noop),
            request_process: Some(host_noop),
            request_callback: Some(host_noop),
        };
        let plugin = ((*factory).create_plugin.unwrap())(factory, &host, id.as_ptr());
        assert!(!plugin.is_null(), "create plugin");
        assert!(((*plugin).init.unwrap())(plugin), "plugin init");

        // Controls.
        let params = ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_PARAMS.as_ptr()) as *const clap_plugin_params;
        assert!(!params.is_null());
        let n = ((*params).count.unwrap())(plugin);
        println!("{n} controls:");
        let mut threshold: Option<clap_param_info> = None;
        let mut input_knob: Option<clap_param_info> = None;
        for i in 0..n {
            let mut info: clap_param_info = std::mem::zeroed();
            assert!(((*params).get_info.unwrap())(plugin, i, &mut info));
            let mut value = 0.0;
            ((*params).get_value.unwrap())(plugin, info.id, &mut value);
            let mut text = [0 as std::ffi::c_char; 64];
            ((*params).value_to_text.unwrap())(plugin, info.id, value, text.as_mut_ptr(), 64);
            println!("  {:<14} {}", cstr(&info.name), cstr(&text));
            if cstr(&info.name) == "Threshold" {
                threshold = Some(info);
            }
            if cstr(&info.name) == "Input" {
                input_knob = Some(info);
            }
        }
        assert_eq!(n, 10, "expected 10 controls");

        // Audio.
        assert!(((*plugin).activate.unwrap())(plugin, 48_000.0, 1, 512), "activate");
        assert!(((*plugin).start_processing.unwrap())(plugin), "start processing");
        let mut events = EventList { events: Vec::new() };
        let mut phase = 0;
        let compressed = run(plugin, 2.0, &mut events, &mut phase);
        println!("Default settings, -6 dBFS sine in: output peak {compressed:.2} dBFS");
        assert!(compressed < -9.0 && compressed > -12.5, "about 4.5 dB of compression expected");

        // Move Threshold to the top (0 dB), as REAPER automation would.
        let t = threshold.expect("threshold control");
        events.events.push(clap_event_param_value {
            header: clap_event_header {
                size: std::mem::size_of::<clap_event_param_value>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_PARAM_VALUE,
                flags: 0,
            },
            param_id: t.id,
            cookie: t.cookie,
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            value: t.max_value,
        });
        let released = run(plugin, 4.0, &mut events, &mut phase);
        println!("Threshold moved to 0 dB: output peak {released:.2} dBFS");
        // Only the default 20% Colour is left, which rounds -6 dBFS peaks by about half a dB.
        assert!(released > -7.0 && released < -5.5, "almost no compression expected");

        // Turn Input down 12 dB: the whole output should drop by about that much.
        let inp = input_knob.expect("input control");
        events.events.push(clap_event_param_value {
            header: clap_event_header {
                size: std::mem::size_of::<clap_event_param_value>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_PARAM_VALUE,
                flags: 0,
            },
            param_id: inp.id,
            cookie: inp.cookie,
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            // The plugin shows its controls to hosts on a 0 to 1 scale; Input
            // runs from -24 to +12 dB, so -12 dB sits a third of the way up.
            value: inp.min_value + (inp.max_value - inp.min_value) * (12.0 / 36.0),
        });
        let trimmed = run(plugin, 4.0, &mut events, &mut phase);
        println!("Input turned to -12 dB: output peak {trimmed:.2} dBFS");
        assert!(trimmed > -18.8 && trimmed < -17.2, "about 12 dB quieter expected");

        ((*plugin).stop_processing.unwrap())(plugin);
        ((*plugin).deactivate.unwrap())(plugin);

        // Save and reload settings, the way REAPER stores them in a project.
        let state = ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_STATE.as_ptr()) as *const clap_plugin_state;
        assert!(!state.is_null());
        let mut saved: Vec<u8> = Vec::new();
        let ostream = clap_ostream { ctx: &mut saved as *mut Vec<u8> as *mut c_void, write: Some(write_stream) };
        assert!(((*state).save.unwrap())(plugin, &ostream), "save state");
        println!("Saved settings: {} bytes", saved.len());
        let text = String::from_utf8_lossy(&saved);
        assert!(text.contains("threshold"), "saved settings should name the threshold");

        let plugin2 = ((*factory).create_plugin.unwrap())(factory, &host, id.as_ptr());
        assert!(((*plugin2).init.unwrap())(plugin2));
        let mut reader = Reader { data: saved, pos: 0 };
        let istream = clap_istream { ctx: &mut reader as *mut Reader as *mut c_void, read: Some(read_stream) };
        let state2 = ((*plugin2).get_extension.unwrap())(plugin2, CLAP_EXT_STATE.as_ptr()) as *const clap_plugin_state;
        assert!(((*state2).load.unwrap())(plugin2, &istream), "load state");
        let params2 = ((*plugin2).get_extension.unwrap())(plugin2, CLAP_EXT_PARAMS.as_ptr()) as *const clap_plugin_params;
        let mut v = 0.0;
        ((*params2).get_value.unwrap())(plugin2, t.id, &mut v);
        assert!((v - t.max_value).abs() < 1e-6, "reloaded threshold should be the moved value, got {v}");
        println!("Reloaded settings into a fresh copy: threshold restored");

        ((*plugin2).destroy.unwrap())(plugin2);
        ((*plugin).destroy.unwrap())(plugin);
        (entry.deinit.unwrap())();
        println!("ALL CHECKS PASSED");
    }
}
