//! The part of NVIDIA's encoder interface that is used here, version 12.0. The layout follows
//! `nvEncodeAPI.h` from the MIT licensed nv-codec-headers. The tests hold the sizes that a C compiler gives.

use std::ffi::{c_char, c_void};
use windows::core::GUID;

pub const API_VERSION: u32 = 12;

pub const fn version(of_struct: u32) -> u32 {
    API_VERSION | (of_struct << 16) | (0x7 << 28)
}

pub const CAPS_PARAM_VER: u32 = version(1);
pub const CREATE_BITSTREAM_BUFFER_VER: u32 = version(1);
pub const CONFIG_VER: u32 = version(8) | 1 << 31;
pub const INITIALIZE_PARAMS_VER: u32 = version(5) | 1 << 31;
pub const PRESET_CONFIG_VER: u32 = version(4) | 1 << 31;
pub const PIC_PARAMS_VER: u32 = version(6) | 1 << 31;
pub const LOCK_BITSTREAM_VER: u32 = version(2);
pub const MAP_INPUT_RESOURCE_VER: u32 = version(4);
pub const REGISTER_RESOURCE_VER: u32 = version(4);
pub const SEQUENCE_PARAM_PAYLOAD_VER: u32 = version(1);
pub const EVENT_PARAMS_VER: u32 = version(1);
pub const OPEN_SESSION_VER: u32 = version(1);
pub const FUNCTION_LIST_VER: u32 = version(2);

pub const CODEC_H264: GUID = GUID::from_u128(0x6bc82762_4e63_4ca4_aa85_1e50f321f6bf);
pub const CODEC_HEVC: GUID = GUID::from_u128(0x790cdc88_4522_4d7b_9425_bda9975f7603);
pub const CODEC_AV1: GUID = GUID::from_u128(0x0a352289_0aa7_4759_862d_5d15cd16d254);
pub const PROFILE_H264_HIGH: GUID = GUID::from_u128(0xe7cbc309_4f7a_4b89_af2a_d537c92be310);
pub const PROFILE_HEVC_MAIN: GUID = GUID::from_u128(0xb514c39a_b55b_40fa_878f_f1253b4dfdec);
pub const PROFILE_AV1_MAIN: GUID = GUID::from_u128(0x5f2a39f5_f14e_4f95_9a9e_b76d568fcf97);
/// P1, the fastest, to P7, the best.
pub const PRESETS: [GUID; 7] = [
    GUID::from_u128(0xfc0a8d3e_45f8_4cf8_80c7_298871590ebf),
    GUID::from_u128(0xf581cfb8_88d6_4381_93f0_df13f9c27dab),
    GUID::from_u128(0x36850110_3a07_441f_94d5_3670631f91f6),
    GUID::from_u128(0x90a7b826_df06_4862_b9d2_cd6d73a08681),
    GUID::from_u128(0x21c6e6b4_297a_4cba_998f_b6cbde72ade3),
    GUID::from_u128(0x8e75c279_6299_4ab6_8302_0b215a335cf5),
    GUID::from_u128(0x84848c12_6f71_4c13_931b_53e283f57974),
];

pub const TUNING_HIGH_QUALITY: u32 = 1;
pub const RC_VBR: u32 = 1;
pub const TWO_PASS_QUARTER: u32 = 1;
pub const DEVICE_DIRECTX: u32 = 0;
pub const RESOURCE_DIRECTX: u32 = 0;
pub const FORMAT_NV12: u32 = 1;
pub const PIC_STRUCT_FRAME: u32 = 1;
pub const PIC_FLAG_FORCE_IDR: u32 = 2;
pub const PIC_FLAG_EOS: u32 = 8;
pub const PIC_TYPE_IDR: u32 = 3;
pub const INFINITE_GOP: u32 = u32::MAX;
pub const BFRAME_REF_MIDDLE: u32 = 2;
pub const RC_ENABLE_AQ: u32 = 1 << 3;
pub const RC_AQ_STRENGTH: u32 = 0xf << 12;
pub const RC_LOOKAHEAD: u32 = 1 << 5;
pub const H264_REPEAT_HEADERS: u32 = 1 << 12;
pub const HEVC_REPEAT_HEADERS: u32 = 1 << 7;
pub const AV1_REPEAT_HEADERS: u32 = 1 << 5;
pub const BT709: u32 = 1;

pub const CAPS_MAX_BFRAMES: u32 = 0;
pub const CAPS_WIDTH_MAX: u32 = 16;
pub const CAPS_HEIGHT_MAX: u32 = 17;
pub const CAPS_BFRAME_REF: u32 = 43;

pub const SUCCESS: i32 = 0;
pub const NEED_MORE_INPUT: i32 = 17;

#[repr(C)]
pub struct CapsParam {
    pub version: u32,
    pub caps: u32,
    pub reserved: [u32; 62],
}

#[repr(C)]
pub struct CreateBitstreamBuffer {
    pub version: u32,
    pub size: u32,
    pub memory_heap: u32,
    pub reserved: u32,
    pub buffer: *mut c_void,
    pub buffer_ptr: *mut c_void,
    pub reserved1: [u32; 58],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Qp {
    pub inter_p: u32,
    pub inter_b: u32,
    pub intra: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RcParams {
    pub version: u32,
    pub mode: u32,
    pub const_qp: Qp,
    pub average_bitrate: u32,
    pub max_bitrate: u32,
    pub vbv_size: u32,
    pub vbv_initial_delay: u32,
    pub flags: u32,
    pub min_qp: Qp,
    pub max_qp: Qp,
    pub initial_qp: Qp,
    pub temporal_layer_mask: u32,
    pub temporal_layer_qp: [u8; 8],
    pub target_quality: u8,
    pub target_quality_lsb: u8,
    pub lookahead_depth: u16,
    pub low_delay_key_frame_scale: u8,
    pub qp_index_offsets: [i8; 3],
    pub qp_map_mode: u32,
    pub multi_pass: u32,
    pub alpha_ratio: u32,
    pub chroma_qp_offsets: [i8; 2],
    pub reserved2: u16,
    pub reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vui {
    pub overscan_present: u32,
    pub overscan: u32,
    pub signal_type_present: u32,
    pub video_format: u32,
    pub full_range: u32,
    pub colour_present: u32,
    pub primaries: u32,
    pub transfer: u32,
    pub matrix: u32,
    pub chroma_location_present: u32,
    pub chroma_location_top: u32,
    pub chroma_location_bottom: u32,
    pub bitstream_restriction: u32,
    pub timing_present: u32,
    pub units_in_tick: u32,
    pub time_scale: u32,
    pub reserved: [u32; 12],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConfigH264 {
    pub flags: u32,
    pub level: u32,
    pub idr_period: u32,
    pub separate_colour_plane: u32,
    pub disable_deblocking: u32,
    pub temporal_layers: u32,
    pub sps_id: u32,
    pub pps_id: u32,
    pub adaptive_transform: u32,
    pub fmo: u32,
    pub bdirect: u32,
    pub entropy: u32,
    pub stereo: u32,
    pub intra_refresh_period: u32,
    pub intra_refresh_count: u32,
    pub max_ref_frames: u32,
    pub slice_mode: u32,
    pub slice_mode_data: u32,
    pub vui: Vui,
    pub ltr_frames: u32,
    pub ltr_trust: u32,
    pub chroma_format: u32,
    pub max_temporal_layers: u32,
    pub bframes_as_ref: u32,
    pub refs_l0: u32,
    pub refs_l1: u32,
    pub reserved1: [u32; 267],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConfigHevc {
    pub level: u32,
    pub tier: u32,
    pub min_cu: u32,
    pub max_cu: u32,
    pub flags: u32,
    pub idr_period: u32,
    pub intra_refresh_period: u32,
    pub intra_refresh_count: u32,
    pub max_ref_frames: u32,
    pub ltr_frames: u32,
    pub vps_id: u32,
    pub sps_id: u32,
    pub pps_id: u32,
    pub slice_mode: u32,
    pub slice_mode_data: u32,
    pub max_temporal_layers: u32,
    pub vui: Vui,
    pub ltr_trust: u32,
    pub bframes_as_ref: u32,
    pub refs_l0: u32,
    pub refs_l1: u32,
    pub reserved1: [u32; 214],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConfigAv1 {
    pub level: u32,
    pub tier: u32,
    pub min_part: u32,
    pub max_part: u32,
    pub flags: u32,
    pub idr_period: u32,
    pub intra_refresh_period: u32,
    pub intra_refresh_count: u32,
    pub max_ref_frames: u32,
    pub tile_columns: u32,
    pub tile_rows: u32,
    pub tile_widths: *mut u32,
    pub tile_heights: *mut u32,
    pub max_temporal_layers: u32,
    pub primaries: u32,
    pub transfer: u32,
    pub matrix: u32,
    pub full_range: u32,
    pub chroma_position: u32,
    pub bframes_as_ref: u32,
    pub film_grain: *mut c_void,
    pub refs_forward: u32,
    pub refs_backward: u32,
    pub reserved1: [u32; 235],
    pub reserved2: [*mut c_void; 62],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union CodecConfig {
    pub h264: ConfigH264,
    pub hevc: ConfigHevc,
    pub av1: ConfigAv1,
    pub reserved: [u32; 320],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Config {
    pub version: u32,
    pub profile: GUID,
    pub gop_length: u32,
    pub frame_interval_p: i32,
    pub monochrome: u32,
    pub frame_field_mode: u32,
    pub mv_precision: u32,
    pub rc: RcParams,
    pub codec: CodecConfig,
    pub reserved: [u32; 278],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
pub struct InitializeParams {
    pub version: u32,
    pub codec: GUID,
    pub preset: GUID,
    pub width: u32,
    pub height: u32,
    pub aspect_width: u32,
    pub aspect_height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub enable_async: u32,
    pub enable_ptd: u32,
    pub flags: u32,
    pub private_size: u32,
    pub private: *mut c_void,
    pub config: *mut Config,
    pub max_width: u32,
    pub max_height: u32,
    pub me_hints: [[u32; 4]; 2],
    pub tuning: u32,
    pub buffer_format: u32,
    pub reserved: [u32; 287],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
pub struct PresetConfig {
    pub version: u32,
    pub config: Config,
    pub reserved1: [u32; 255],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
pub struct PicParams {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub flags: u32,
    pub frame_index: u32,
    pub timestamp: u64,
    pub duration: u64,
    pub input: *mut c_void,
    pub output: *mut c_void,
    pub completion_event: *mut c_void,
    pub buffer_format: u32,
    pub picture_struct: u32,
    pub picture_type: u32,
    /// Nothing in here is used. Its largest member is the one for H.264.
    pub codec: CodecPicParams,
    pub me_hints: [[u32; 4]; 2],
    pub me_external_hints: *mut c_void,
    pub reserved1: [u32; 6],
    pub reserved2: [*mut c_void; 2],
    pub qp_delta_map: *mut i8,
    pub qp_delta_map_size: u32,
    pub reserved_bits: u32,
    pub me_hint_ref_distance: [u16; 2],
    pub alpha_buffer: *mut c_void,
    pub me_external_sb_hints: *mut c_void,
    pub me_sb_hints_count: u32,
    pub reserved3: [u32; 285],
    pub reserved4: [*mut c_void; 58],
}

#[repr(C, align(8))]
pub struct CodecPicParams(pub [u8; CODEC_PIC_PARAMS_SIZE]);

#[repr(C)]
pub struct LockBitstream {
    pub version: u32,
    pub flags: u32,
    pub buffer: *mut c_void,
    pub slice_offsets: *mut u32,
    pub frame_index: u32,
    pub hw_status: u32,
    pub slices: u32,
    pub size: u32,
    pub timestamp: u64,
    pub duration: u64,
    pub data: *mut c_void,
    pub picture_type: u32,
    pub picture_struct: u32,
    pub average_qp: u32,
    pub satd: u32,
    pub ltr_index: u32,
    pub ltr_bitmap: u32,
    pub temporal_id: u32,
    pub reserved: [u32; 12],
    pub intra_blocks: u32,
    pub inter_blocks: u32,
    pub average_mvx: i32,
    pub average_mvy: i32,
    pub alpha_size: u32,
    pub reserved1: [u32; 218],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
pub struct MapInputResource {
    pub version: u32,
    pub sub_resource: u32,
    pub input_resource: *mut c_void,
    pub registered: *mut c_void,
    pub mapped: *mut c_void,
    pub mapped_format: u32,
    pub reserved1: [u32; 251],
    pub reserved2: [*mut c_void; 63],
}

#[repr(C)]
pub struct RegisterResource {
    pub version: u32,
    pub resource_type: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub sub_resource: u32,
    pub resource: *mut c_void,
    pub registered: *mut c_void,
    pub format: u32,
    pub usage: u32,
    pub fence: *mut c_void,
    pub reserved1: [u32; 247],
    pub reserved2: [*mut c_void; 61],
}

#[repr(C)]
pub struct SequenceParamPayload {
    pub version: u32,
    pub size: u32,
    pub sps_id: u32,
    pub pps_id: u32,
    pub buffer: *mut c_void,
    pub written: *mut u32,
    pub reserved: [u32; 250],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
pub struct EventParams {
    pub version: u32,
    pub reserved: u32,
    pub event: *mut c_void,
    pub reserved1: [u32; 253],
    pub reserved2: [*mut c_void; 64],
}

#[repr(C)]
pub struct OpenSession {
    pub version: u32,
    pub device_type: u32,
    pub device: *mut c_void,
    pub reserved: *mut c_void,
    pub api_version: u32,
    pub reserved1: [u32; 253],
    pub reserved2: [*mut c_void; 64],
}

type Encoder = *mut c_void;
type Unused = *const c_void;
type Call<T> = Option<unsafe extern "system" fn(Encoder, T) -> i32>;

#[repr(C)]
pub struct FunctionList {
    pub version: u32,
    pub reserved: u32,
    pub open_session: Unused,
    pub codec_count: Call<*mut u32>,
    pub profile_count: Unused,
    pub profiles: Unused,
    pub codecs: Option<unsafe extern "system" fn(Encoder, *mut GUID, u32, *mut u32) -> i32>,
    pub format_count: Unused,
    pub formats: Unused,
    pub caps: Option<unsafe extern "system" fn(Encoder, GUID, *mut CapsParam, *mut i32) -> i32>,
    pub preset_count: Unused,
    pub presets: Unused,
    pub preset_config: Unused,
    pub initialize: Call<*mut InitializeParams>,
    pub create_input: Unused,
    pub destroy_input: Unused,
    pub create_bitstream: Call<*mut CreateBitstreamBuffer>,
    pub destroy_bitstream: Call<*mut c_void>,
    pub encode: Call<*mut PicParams>,
    pub lock_bitstream: Call<*mut LockBitstream>,
    pub unlock_bitstream: Call<*mut c_void>,
    pub lock_input: Unused,
    pub unlock_input: Unused,
    pub encode_stats: Unused,
    pub sequence_params: Call<*mut SequenceParamPayload>,
    pub register_event: Call<*mut EventParams>,
    pub unregister_event: Call<*mut EventParams>,
    pub map_input: Call<*mut MapInputResource>,
    pub unmap_input: Call<*mut c_void>,
    pub destroy: Option<unsafe extern "system" fn(Encoder) -> i32>,
    pub invalidate_refs: Unused,
    pub open_session_ex: Option<unsafe extern "system" fn(*mut OpenSession, *mut Encoder) -> i32>,
    pub register_resource: Call<*mut RegisterResource>,
    pub unregister_resource: Call<*mut c_void>,
    pub reconfigure: Unused,
    pub reserved1: Unused,
    pub create_mv_buffer: Unused,
    pub destroy_mv_buffer: Unused,
    pub run_motion_estimation: Unused,
    pub last_error: Option<unsafe extern "system" fn(Encoder) -> *const c_char>,
    pub set_cuda_streams: Unused,
    pub preset_config_ex:
        Option<unsafe extern "system" fn(Encoder, GUID, GUID, u32, *mut PresetConfig) -> i32>,
    pub sequence_params_ex: Unused,
    pub reserved2: [Unused; 277],
}

pub type CreateInstance = unsafe extern "system" fn(*mut FunctionList) -> i32;
pub type MaxSupportedVersion = unsafe extern "system" fn(*mut u32) -> i32;

/// The union in C is as large as its largest member.
pub const CODEC_PIC_PARAMS_SIZE: usize = 1552;

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn the_layout_is_the_one_of_the_c_header() {
        assert_eq!(CONFIG_VER, 0xf008_000c);
        assert_eq!(size_of::<CapsParam>(), 256);
        assert_eq!(size_of::<CreateBitstreamBuffer>(), 776);
        assert_eq!(size_of::<RcParams>(), 128);
        assert_eq!(size_of::<ConfigH264>(), 1792);
        assert_eq!(size_of::<ConfigHevc>(), 1560);
        assert_eq!(size_of::<ConfigAv1>(), 1552);
        assert_eq!(size_of::<CodecConfig>(), 1792);
        assert_eq!(size_of::<Config>(), 3584);
        assert_eq!(size_of::<InitializeParams>(), 1808);
        assert_eq!(size_of::<PresetConfig>(), 5128);
        assert_eq!(size_of::<PicParams>(), 3360);
        assert_eq!(size_of::<LockBitstream>(), 1544);
        assert_eq!(size_of::<MapInputResource>(), 1544);
        assert_eq!(size_of::<RegisterResource>(), 1536);
        assert_eq!(size_of::<SequenceParamPayload>(), 1544);
        assert_eq!(size_of::<EventParams>(), 1544);
        assert_eq!(size_of::<OpenSession>(), 1552);
        assert_eq!(size_of::<FunctionList>(), 2552);
        assert_eq!(offset_of!(Config, rc), 40);
        assert_eq!(offset_of!(Config, codec), 168);
        assert_eq!(offset_of!(RcParams, multi_pass), 100);
        assert_eq!(offset_of!(ConfigH264, vui), 72);
        assert_eq!(offset_of!(ConfigH264, bframes_as_ref), 200);
        assert_eq!(offset_of!(ConfigHevc, bframes_as_ref), 180);
        assert_eq!(offset_of!(ConfigAv1, bframes_as_ref), 88);
        assert_eq!(offset_of!(InitializeParams, config), 88);
        assert_eq!(offset_of!(InitializeParams, tuning), 136);
        assert_eq!(offset_of!(PicParams, picture_type), 72);
        assert_eq!(offset_of!(PicParams, codec), 80);
        assert_eq!(offset_of!(PicParams, qp_delta_map), 1712);
        assert_eq!(offset_of!(LockBitstream, data), 56);
        assert_eq!(offset_of!(LockBitstream, picture_type), 64);
        assert_eq!(offset_of!(RegisterResource, registered), 32);
        assert_eq!(offset_of!(FunctionList, open_session_ex), 240);
        assert_eq!(offset_of!(FunctionList, preset_config_ex), 320);
    }
}
