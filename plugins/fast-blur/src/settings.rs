//! Settings as OBS stores and shows them.

use crate::text::text;
use fast_blur_plan::{Algorithm, Direction, Edges, Quality, Settings};
use obs_sys::*;
use std::ffi::{CStr, c_longlong};

const ALGORITHM: &CStr = c"algorithm";
const RADIUS: &CStr = c"radius";
const QUALITY: &CStr = c"quality";
const DIRECTION: &CStr = c"direction";
const EDGES: &CStr = c"edges";
const MAX_RADIUS: f64 = 300.0;

// These numbers are saved in users' scene collections. Never renumber them.
const fn algorithm_id(a: Algorithm) -> c_longlong {
    match a {
        Algorithm::Gaussian => 0,
        Algorithm::Box => 1,
        Algorithm::DualKawase => 2,
    }
}

const fn quality_id(q: Quality) -> c_longlong {
    match q {
        Quality::Fast => 0,
        Quality::Balanced => 1,
        Quality::High => 2,
    }
}

const fn direction_id(d: Direction) -> c_longlong {
    match d {
        Direction::Both => 0,
        Direction::Horizontal => 1,
        Direction::Vertical => 2,
    }
}

const fn edges_id(e: Edges) -> c_longlong {
    match e {
        Edges::Repeat => 0,
        Edges::Transparent => 1,
    }
}

fn direction_from(id: c_longlong) -> Direction {
    match id {
        1 => Direction::Horizontal,
        2 => Direction::Vertical,
        _ => Direction::Both,
    }
}

fn edges_from(id: c_longlong) -> Edges {
    if id == 1 { Edges::Transparent } else { Edges::Repeat }
}

fn algorithm_from(id: c_longlong) -> Algorithm {
    match id {
        0 => Algorithm::Gaussian,
        1 => Algorithm::Box,
        _ => Algorithm::DualKawase,
    }
}

fn quality_from(id: c_longlong) -> Quality {
    match id {
        0 => Quality::Fast,
        2 => Quality::High,
        _ => Quality::Balanced,
    }
}

pub unsafe fn read(data: *mut obs_data_t) -> Settings {
    unsafe {
        Settings {
            algorithm: algorithm_from(obs_data_get_int(data, ALGORITHM.as_ptr())),
            quality: quality_from(obs_data_get_int(data, QUALITY.as_ptr())),
            direction: direction_from(obs_data_get_int(data, DIRECTION.as_ptr())),
            edges: edges_from(obs_data_get_int(data, EDGES.as_ptr())),
            radius: obs_data_get_double(data, RADIUS.as_ptr()).clamp(0.0, MAX_RADIUS) as f32,
        }
    }
}

pub unsafe extern "C" fn defaults(data: *mut obs_data_t) {
    unsafe {
        obs_data_set_default_int(data, ALGORITHM.as_ptr(), algorithm_id(Algorithm::DualKawase));
        obs_data_set_default_int(data, QUALITY.as_ptr(), quality_id(Quality::Balanced));
        obs_data_set_default_int(data, DIRECTION.as_ptr(), direction_id(Direction::Both));
        obs_data_set_default_int(data, EDGES.as_ptr(), edges_id(Edges::Repeat));
        obs_data_set_default_double(data, RADIUS.as_ptr(), 20.0);
    }
}

pub unsafe fn properties() -> *mut obs_properties_t {
    let t = text();
    unsafe {
        let props = obs_properties_create();

        let algorithm = add_list(
            props,
            ALGORITHM,
            t.algorithm,
            &[
                (t.kawase, algorithm_id(Algorithm::DualKawase)),
                (t.gaussian, algorithm_id(Algorithm::Gaussian)),
                (t.box_blur, algorithm_id(Algorithm::Box)),
            ],
        );
        obs_property_set_modified_callback(algorithm, algorithm_changed);

        let radius =
            obs_properties_add_float_slider(props, RADIUS.as_ptr(), t.radius.as_ptr(), 0.0, MAX_RADIUS, 0.5);
        obs_property_float_set_suffix(radius, c" px".as_ptr());

        add_list(
            props,
            DIRECTION,
            t.direction,
            &[
                (t.both, direction_id(Direction::Both)),
                (t.horizontal, direction_id(Direction::Horizontal)),
                (t.vertical, direction_id(Direction::Vertical)),
            ],
        );

        add_list(
            props,
            EDGES,
            t.edges,
            &[(t.repeat, edges_id(Edges::Repeat)), (t.transparent, edges_id(Edges::Transparent))],
        );

        add_list(
            props,
            QUALITY,
            t.quality,
            &[
                (t.fast, quality_id(Quality::Fast)),
                (t.balanced, quality_id(Quality::Balanced)),
                (t.high, quality_id(Quality::High)),
            ],
        );
        props
    }
}

unsafe fn add_list(
    props: *mut obs_properties_t,
    key: &CStr,
    label: &CStr,
    items: &[(&CStr, c_longlong)],
) -> *mut obs_property_t {
    unsafe {
        let list = obs_properties_add_list(
            props,
            key.as_ptr(),
            label.as_ptr(),
            OBS_COMBO_TYPE_LIST,
            OBS_COMBO_FORMAT_INT,
        );
        for (name, value) in items {
            obs_property_list_add_int(list, name.as_ptr(), *value);
        }
        list
    }
}

/// Dual Kawase has no quality levels, so hide the option.
unsafe extern "C" fn algorithm_changed(
    props: *mut obs_properties_t,
    _property: *mut obs_property_t,
    data: *mut obs_data_t,
) -> bool {
    unsafe {
        let quality = obs_properties_get(props, QUALITY.as_ptr());
        obs_property_set_visible(quality, read(data).algorithm != Algorithm::DualKawase);
    }
    true
}
