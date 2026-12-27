//! Picture effects and transitions as data: what they are called, what can be changed, and their shaders.

use serde::Serialize;
pub use snapclutch_dsp::{ParamSpec, Scale};
use std::sync::OnceLock;

/// Most parameters an effect can have. They travel as four groups of four numbers.
pub const MOST_PARAMS: usize = 16;

#[derive(Clone, Debug, Serialize)]
pub struct ShaderSpec {
    pub kind: &'static str,
    pub name: &'static str,
    /// One short plain sentence.
    pub about: &'static str,
    pub group: &'static str,
    pub params: &'static [ParamSpec],
    /// Goes after the prelude, and is a whole fragment shader with it.
    pub shader: String,
    /// How often it is drawn, each time over what came out before.
    pub passes: u32,
    /// It needs the blurred copies of its picture.
    pub blur: bool,
}

impl ShaderSpec {
    /// The value that a shader gets: in range, whole for choices, and the default if it is no number.
    pub(crate) fn sanitize(spec: &ParamSpec, value: f32) -> f32 {
        if !value.is_finite() {
            return spec.default;
        }
        let value = value.clamp(spec.min, spec.max);
        if spec.choices.is_empty() {
            value
        } else {
            value.round()
        }
    }
}

struct Entry {
    kind: &'static str,
    name: &'static str,
    about: &'static str,
    group: &'static str,
    params: &'static [ParamSpec],
    body: &'static str,
    passes: u32,
}

const fn param(
    id: &'static str,
    name: &'static str,
    range: (f32, f32),
    default: f32,
    step: f32,
    unit: &'static str,
) -> ParamSpec {
    ParamSpec {
        id,
        name,
        min: range.0,
        max: range.1,
        default,
        step,
        unit,
        scale: Scale::Linear,
        choices: &[],
    }
}

const fn percent(id: &'static str, name: &'static str, default: f32) -> ParamSpec {
    param(id, name, (0.0, 100.0), default, 1.0, "%")
}

/// From -100 to 100, where 0 changes nothing.
const fn both_ways(id: &'static str, name: &'static str, default: f32) -> ParamSpec {
    param(id, name, (-100.0, 100.0), default, 1.0, "%")
}

/// Pixels of a picture that is 1080 high.
const fn pixels(
    id: &'static str,
    name: &'static str,
    range: (f32, f32),
    default: f32,
) -> ParamSpec {
    param(id, name, range, default, 1.0, "px")
}

const fn degrees(
    id: &'static str,
    name: &'static str,
    range: (f32, f32),
    default: f32,
) -> ParamSpec {
    param(id, name, range, default, 1.0, "°")
}

const fn color(id: &'static str, name: &'static str, default: u32) -> ParamSpec {
    param(
        id,
        name,
        (0.0, 0xffffff as f32),
        default as f32,
        1.0,
        "color",
    )
}

const fn choice(
    id: &'static str,
    name: &'static str,
    choices: &'static [&'static str],
    default: f32,
) -> ParamSpec {
    ParamSpec {
        choices,
        ..param(
            id,
            name,
            (0.0, choices.len() as f32 - 1.0),
            default,
            1.0,
            "",
        )
    }
}

const fn switch(id: &'static str, name: &'static str) -> ParamSpec {
    choice(id, name, &["Off", "On"], 0.0)
}

const X: ParamSpec = percent("x", "Across", 50.0);
const Y: ParamSpec = percent("y", "Down", 50.0);
const EVERY: ParamSpec = param("every", "Repeat every", (0.0, 10.0), 0.0, 0.01, "s");
const SIDE: ParamSpec = choice("side", "From", &["Left", "Right", "Top", "Bottom"], 1.0);

macro_rules! entries {
    ($folder:literal: $($kind:ident $(= $file:literal)?, $name:literal, $group:ident, $about:literal, $passes:literal, [$($param:expr),* $(,)?];)*) => {
        &[$(Entry {
            kind: stringify!($kind),
            name: $name,
            about: $about,
            group: $group,
            params: { const PARAMS: &[ParamSpec] = &[$($param),*]; PARAMS },
            body: entries!(@body $folder, $kind $(, $file)?),
            passes: $passes,
        }),*]
    };
    (@body $folder:literal, $kind:ident) => {
        include_str!(concat!("../shaders/", $folder, "/", stringify!($kind), ".glsl"))
    };
    (@body $folder:literal, $kind:ident, $file:literal) => {
        include_str!(concat!("../shaders/", $folder, "/", $file, ".glsl"))
    };
}

const COLOR: &str = "Colour";
const LOOK: &str = "Looks";
const LIGHT: &str = "Light";
const BLUR: &str = "Blur";
const MOVE: &str = "Movement";
const RETRO: &str = "Glitch and retro";
const SHAPE: &str = "Distort";
const FOCUS: &str = "Focus";
const CUT: &str = "Cut out";
const FRAME: &str = "Frame and texture";
const SIMPLE: &str = "Simple";
const CAMERA: &str = "Camera";
const FORM: &str = "Shapes";
const WILD: &str = "Special";

#[rustfmt::skip]
const EFFECTS: &[Entry] = entries! { "effects":
    exposure, "Exposure", COLOR, "Makes the picture brighter or darker, like a camera would.", 1,
        [param("stops", "Exposure", (-4.0, 4.0), 0.5, 0.05, "")];
    contrast, "Contrast", COLOR, "Pulls dark and bright apart, or brings them closer.", 1,
        [both_ways("amount", "Amount", 30.0), param("middle", "Middle", (10.0, 90.0), 45.0, 1.0, "%")];
    highlights, "Highlights and shadows", COLOR, "Brings back detail in bright and dark places.", 1,
        [both_ways("highlights", "Highlights", -30.0), both_ways("shadows", "Shadows", 40.0),
         both_ways("whites", "Whites", 0.0), both_ways("blacks", "Blacks", 0.0)];
    saturation, "Saturation", COLOR, "Makes all colours stronger or paler.", 1,
        [param("amount", "Amount", (0.0, 300.0), 135.0, 1.0, "%")];
    vibrance, "Vibrance", COLOR, "Makes pale colours stronger and spares skin and what is strong already.", 1,
        [both_ways("amount", "Amount", 50.0)];
    temperature, "Temperature", COLOR, "Makes the light warmer or colder.", 1,
        [both_ways("warmth", "Warmth", 30.0), both_ways("tint", "Tint", 0.0)];
    wheels, "Lift, gamma, gain", COLOR, "Grades shadows, middle tones and highlights on their own.", 1,
        [both_ways("lift", "Lift", 0.0), color("dark", "Shadow colour", 0x808080),
         both_ways("gamma", "Gamma", 0.0), color("middle", "Middle colour", 0x808080),
         both_ways("gain", "Gain", 0.0), color("light", "Highlight colour", 0x808080)];
    hue, "Hue", COLOR, "Turns every colour into another one.", 1,
        [degrees("angle", "Angle", (-180.0, 180.0), 60.0)];
    bw, "Black and white", COLOR, "Takes the colours away.", 1,
        [percent("amount", "Amount", 100.0), choice("filter", "Filter", &["None", "Red", "Green", "Blue"], 0.0),
         percent("contrast", "Contrast", 30.0)];
    sepia, "Sepia", COLOR, "The brown of old photographs.", 1, [percent("amount", "Amount", 100.0)];
    duotone, "Two colours", COLOR, "Draws everything with two colours only.", 1,
        [color("dark", "Dark", 0x1b1464), color("light", "Bright", 0xffc65c),
         percent("contrast", "Contrast", 40.0), percent("amount", "Amount", 100.0)];
    posterize, "Posterize", COLOR, "Few steps of brightness, like a printed poster.", 1,
        [param("steps", "Steps", (2.0, 16.0), 5.0, 1.0, ""), percent("softness", "Softness", 15.0)];
    invert, "Invert", COLOR, "Turns the picture into its negative.", 1, [percent("amount", "Amount", 100.0)];

    cinematic, "Cinematic", LOOK, "Teal shadows and warm light, as in many films.", 1, [percent("amount", "Amount", 80.0)];
    vintage, "Vintage", LOOK, "Faded film with darker corners.", 1, [percent("amount", "Amount", 85.0)];
    neon, "Neon", LOOK, "Pink and cyan light of a city at night.", 1, [percent("amount", "Amount", 80.0)];
    night, "Night", LOOK, "Turns day into a blue night.", 1, [percent("amount", "Amount", 85.0)];
    bleach, "Bleached", LOOK, "Hard contrast with little colour, as in war films.", 1, [percent("amount", "Amount", 80.0)];
    dream, "Dream", LOOK, "Soft, bright and a little pink.", 1, [percent("amount", "Amount", 80.0)];
    thermal, "Heat camera", LOOK, "Shows brightness as heat.", 1, [percent("amount", "Amount", 100.0)];

    glow, "Glow", LIGHT, "Bright places shine onto what is around them.", 2,
        [percent("amount", "Amount", 55.0), percent("threshold", "From brightness", 60.0),
         percent("size", "Size", 50.0), color("color", "Colour", 0xffffff)];
    streaks, "Light streaks", LIGHT, "Long horizontal streaks from bright places, as from a cinema lens.", 2,
        [percent("amount", "Amount", 60.0), percent("threshold", "From brightness", 75.0),
         percent("length", "Length", 60.0), color("color", "Colour", 0x6fb4ff)];
    lightleak, "Light leak", LIGHT, "Warm light that falls into the camera and wanders.", 1,
        [percent("amount", "Amount", 70.0), color("color", "Colour", 0xff7a2a),
         param("speed", "Speed", (0.0, 5.0), 1.0, 0.1, "x")];
    flash, "Flash", LIGHT, "A flash at the start of the clip, or again and again.", 1,
        [percent("amount", "Amount", 90.0), param("length", "Length", (0.05, 3.0), 0.35, 0.05, "s"),
         EVERY, color("color", "Colour", 0xffffff)];
    vignette, "Vignette", LIGHT, "Darker corners that lead the eye to the middle.", 1,
        [percent("amount", "Amount", 60.0), percent("size", "Size", 45.0), percent("softness", "Softness", 60.0),
         percent("round", "Roundness", 30.0), color("color", "Colour", 0x000000)];
    sparkles, "Sparkles", LIGHT, "Small lights that float up and twinkle.", 1,
        [percent("amount", "Amount", 80.0), percent("density", "Density", 45.0), percent("size", "Size", 50.0),
         param("speed", "Speed", (-3.0, 3.0), 0.5, 0.1, "x"), color("color", "Colour", 0xffe2a0)];

    blur, "Blur", BLUR, "Makes everything soft.", 1, [percent("size", "Amount", 20.0)];
    zoomblur, "Zoom blur", BLUR, "Everything flies towards one point.", 1, [percent("amount", "Amount", 35.0), X, Y];
    motionblur, "Motion blur", BLUR, "Smears the picture in one direction.", 1,
        [percent("length", "Length", 25.0), degrees("angle", "Angle", (-180.0, 180.0), 0.0)];
    sharpen, "Sharpen", BLUR, "Brings out fine detail.", 1,
        [percent("amount", "Amount", 45.0), param("size", "Size", (0.5, 4.0), 1.0, 0.1, "px")];
    tiltshift, "Miniature", BLUR, "Only a stripe is sharp, so the world looks like a toy.", 1,
        [percent("amount", "Amount", 60.0), Y, percent("size", "Sharp part", 25.0),
         percent("softness", "Softness", 40.0), degrees("angle", "Angle", (-90.0, 90.0), 0.0)];

    shake, "Shake", MOVE, "The camera shakes, all the time or after each beat.", 1,
        [percent("amount", "Amount", 40.0), param("speed", "Speed", (1.0, 40.0), 14.0, 0.5, "x"),
         percent("turn", "Turning", 40.0), percent("blur", "Blur", 40.0), EVERY, percent("fade", "Dies away", 0.0)];
    zoompunch, "Zoom punch", MOVE, "Jumps closer on the beat and glides back.", 1,
        [percent("amount", "Amount", 50.0), percent("length", "Length", 45.0), percent("blur", "Blur", 50.0), EVERY, X, Y];

    rgbsplit, "RGB split", RETRO, "Pulls red, green and blue apart.", 1,
        [percent("amount", "Amount", 35.0), degrees("angle", "Angle", (-180.0, 180.0), 0.0),
         percent("lens", "Towards the edge", 0.0), EVERY];
    glitch, "Glitch", RETRO, "A broken signal with jumping stripes and blocks.", 1,
        [percent("amount", "Amount", 55.0), percent("speed", "Speed", 50.0), percent("steady", "All the time", 30.0)];
    vhs, "Video tape", RETRO, "Smeared colours, noise and torn lines of an old tape.", 1,
        [percent("amount", "Amount", 70.0), percent("tracking", "Tracking", 50.0), percent("noise", "Noise", 45.0)];
    crt, "Old screen", RETRO, "Curved glass, lines and coloured dots of a tube screen.", 1,
        [percent("curve", "Curve", 50.0), percent("lines", "Lines", 60.0), percent("fine", "Finer", 30.0)];
    pixelate, "Pixels", RETRO, "Large square pixels.", 1, [pixels("size", "Size", (2.0, 200.0), 16.0)];
    deepfried, "Deep fried", RETRO, "The picture was saved a hundred times.", 1,
        [percent("amount", "Amount", 70.0), percent("blocks", "Blocks", 50.0)];
    halftone, "Comic dots", RETRO, "Printed dots, as in a comic.", 1,
        [percent("amount", "Amount", 100.0), pixels("size", "Size", (4.0, 60.0), 11.0), percent("color", "Colour", 70.0)];
    outlines, "Glowing lines", RETRO, "Only the edges of things are left, as lines of light.", 1,
        [percent("amount", "Amount", 60.0), param("width", "Width", (0.5, 6.0), 1.5, 0.1, "px"),
         percent("dark", "Darken the rest", 85.0), color("color", "Colour", 0x4df3ff)];

    wave, "Waves", SHAPE, "The picture moves like water.", 1,
        [percent("amount", "Amount", 25.0), param("count", "Waves", (0.5, 20.0), 3.0, 0.5, ""),
         param("speed", "Speed", (-5.0, 5.0), 1.0, 0.1, "x"), choice("direction", "Direction", &["Across", "Down", "Both"], 0.0)];
    fisheye, "Fisheye", SHAPE, "Bulges out or pinches in.", 1, [both_ways("amount", "Amount", 55.0), X, Y];
    swirl, "Swirl", SHAPE, "Turns the picture around a point like a whirlpool.", 1,
        [degrees("angle", "Angle", (-720.0, 720.0), 180.0), percent("size", "Size", 50.0), X, Y];
    mirror, "Mirror", SHAPE, "One side is the mirror image of the other.", 1,
        [choice("side", "Keep", &["Left", "Right", "Top", "Bottom", "Corner"], 0.0), percent("line", "Line", 50.0)];
    kaleidoscope, "Kaleidoscope", SHAPE, "Repeats a slice of the picture in a circle.", 1,
        [param("sides", "Slices", (2.0, 16.0), 6.0, 1.0, ""), degrees("angle", "Angle", (-180.0, 180.0), 0.0),
         param("zoom", "Zoom", (0.3, 4.0), 1.2, 0.05, "x"), degrees("speed", "Turns by", (-180.0, 180.0), 0.0)];

    spotlight, "Spotlight", FOCUS, "Darkens everything except one place.", 1,
        [percent("amount", "Amount", 75.0), X, Y, percent("width", "Width", 50.0), percent("height", "Height", 50.0),
         percent("softness", "Softness", 30.0)];
    magnifier, "Magnifier", FOCUS, "Enlarges one place in a round glass.", 1,
        [X, Y, percent("size", "Size", 45.0), param("zoom", "Zoom", (1.0, 10.0), 2.0, 0.1, "x"),
         percent("glass", "Curved glass", 40.0), percent("ring", "Ring", 50.0), color("color", "Ring colour", 0xffffff),
         switch("elsewhere", "Show another place"), percent("from_x", "Place across", 50.0), percent("from_y", "Place down", 50.0)];
    blurarea, "Blur an area", FOCUS, "Hides a place, or everything but a place, behind a blur.", 1,
        [percent("amount", "Amount", 50.0), X, Y, percent("width", "Width", 30.0), percent("height", "Height", 20.0),
         percent("round", "Roundness", 20.0), percent("softness", "Softness", 10.0), choice("outside", "Blur", &["Inside", "Outside"], 0.0)];
    pixelatearea, "Censor an area", FOCUS, "Hides names and faces behind large pixels.", 1,
        [pixels("size", "Size", (6.0, 200.0), 28.0), X, Y, percent("width", "Width", 30.0), percent("height", "Height", 12.0),
         percent("round", "Roundness", 0.0)];

    chromakey, "Green screen", CUT, "Makes one colour transparent.", 1,
        [color("color", "Colour", 0x00c83c), percent("range", "Range", 30.0), percent("softness", "Softness", 25.0),
         percent("spill", "Remove the shine", 70.0), choice("show", "Show", &["Result", "Mask"], 0.0)];
    lumakey, "Brightness key", CUT, "Makes dark or bright places transparent.", 1,
        [percent("level", "Level", 15.0), percent("softness", "Softness", 20.0), choice("remove", "Remove", &["Dark", "Bright"], 0.0)];
    maskbox, "Rectangle mask", CUT, "Shows only a rectangle.", 1,
        [X, Y, percent("width", "Width", 60.0), percent("height", "Height", 60.0), percent("round", "Roundness", 0.0),
         percent("softness", "Softness", 0.0), degrees("angle", "Angle", (-180.0, 180.0), 0.0),
         choice("outside", "Show", &["Inside", "Outside"], 0.0)];
    maskcircle, "Circle mask", CUT, "Shows only a circle.", 1,
        [X, Y, param("size", "Size", (0.0, 300.0), 80.0, 1.0, "%"), param("stretch", "Height", (10.0, 300.0), 100.0, 1.0, "%"),
         percent("softness", "Softness", 0.0), choice("outside", "Show", &["Inside", "Outside"], 0.0)];
    feather, "Soft edges", CUT, "The edges of the clip fade out.", 1,
        [percent("size", "Width", 20.0), percent("round", "Roundness", 20.0)];

    border, "Outline", FRAME, "A line around the clip, or around what was cut out of it.", 1,
        [percent("width", "Width", 20.0), color("color", "Colour", 0xffffff)];
    shadow, "Shadow", FRAME, "The clip floats above what is behind it.", 1,
        [percent("amount", "Amount", 65.0), percent("softness", "Softness", 45.0), percent("distance", "Distance", 20.0),
         degrees("angle", "Angle", (-180.0, 180.0), 60.0), color("color", "Colour", 0x000000)];
    bars, "Cinema bars", FRAME, "Bars that give the picture another shape.", 1,
        [percent("amount", "Amount", 100.0), param("shape", "Shape", (0.5, 3.0), 2.35, 0.01, ":1"), color("color", "Colour", 0x000000)];
    grain, "Film grain", FRAME, "The fine noise of real film.", 1,
        [percent("amount", "Amount", 35.0), param("size", "Size", (1.0, 6.0), 2.0, 0.1, "px"), percent("color", "Colour", 25.0)];
    speedlines, "Speed lines", FRAME, "Lines that rush towards a point, as in a comic.", 1,
        [percent("amount", "Amount", 85.0), percent("density", "Density", 50.0), percent("size", "Free middle", 45.0),
         X, Y, color("color", "Colour", 0xffffff)];
};

#[rustfmt::skip]
const TRANSITIONS: &[Entry] = entries! { "transitions":
    fade, "Cross fade", SIMPLE, "One picture fades into the other.", 1, [];
    dipblack = "dip", "Through black", SIMPLE, "Gets dark, and the next clip comes out of the dark.", 1,
        [color("color", "Colour", 0x000000)];
    dipwhite = "dip", "Through white", SIMPLE, "Gets white, and the next clip comes out of it.", 1,
        [color("color", "Colour", 0xffffff)];
    flash, "Flash", SIMPLE, "A camera flash hides the cut.", 1, [color("color", "Colour", 0xffffff)];
    blur, "Blur", SIMPLE, "Gets blurred, and the next clip gets sharp.", 1, [percent("amount", "Amount", 60.0)];

    slide, "Slide", CAMERA, "The next clip slides over the old one.", 1, [SIDE];
    push, "Push", CAMERA, "The next clip pushes the old one away.", 1, [SIDE];
    whip, "Whip pan", CAMERA, "The camera turns so fast that everything smears.", 1, [SIDE, percent("blur", "Blur", 100.0)];
    zoom, "Zoom", CAMERA, "Rushes into the old clip and arrives in the next one.", 1,
        [choice("out", "Direction", &["In", "Out"], 0.0), percent("blur", "Blur", 60.0)];
    spin, "Spin", CAMERA, "Turns quickly around the middle.", 1,
        [degrees("angle", "Angle", (30.0, 360.0), 180.0), choice("back", "Direction", &["Right", "Left"], 0.0), percent("blur", "Blur", 70.0)];
    cube, "Cube", CAMERA, "Both clips are sides of a cube that turns.", 1, [choice("back", "Direction", &["Left", "Right"], 0.0)];

    wipe, "Wipe", FORM, "A line passes over the picture and leaves the next clip behind.", 1,
        [degrees("angle", "Angle", (-180.0, 180.0), 0.0), percent("softness", "Softness", 10.0)];
    circle, "Circle", FORM, "The next clip opens in a circle.", 1,
        [X, Y, percent("softness", "Softness", 0.0), choice("close", "Circle", &["Opens", "Closes"], 0.0)];
    clock, "Clock", FORM, "A hand goes around once.", 1, [];
    doors, "Doors", FORM, "The old clip parts in the middle.", 1, [choice("direction", "Direction", &["Sideways", "Up and down"], 0.0)];
    blinds, "Blinds", FORM, "Strips turn over, one after the other.", 1,
        [param("count", "Strips", (2.0, 40.0), 10.0, 1.0, ""), degrees("angle", "Angle", (-180.0, 180.0), 0.0)];
    squares, "Squares", FORM, "Squares grow into the next clip.", 1,
        [param("count", "Rows", (2.0, 30.0), 8.0, 1.0, ""), percent("order", "In order", 60.0)];

    glitch, "Glitch", WILD, "The signal breaks and comes back with the next clip.", 1, [percent("amount", "Amount", 80.0)];
    pixelate, "Pixels", WILD, "Falls apart into large pixels and comes together again.", 1, [percent("size", "Size", 60.0)];
    page, "Page", WILD, "The old clip is turned over like a page.", 1, [];
    burn, "Burn", WILD, "The old clip burns away.", 1, [color("color", "Colour", 0xff6a1a)];
    ripple, "Ripple", WILD, "A drop falls in, and the rings bring the next clip.", 1, [percent("amount", "Amount", 60.0), X, Y];
    melt, "Melt", WILD, "Changes by brightness, dark places first.", 1,
        [percent("softness", "Softness", 30.0), choice("bright", "First", &["Dark", "Bright"], 0.0)];
    warp, "Warp", WILD, "Both pictures flow into each other.", 1, [percent("amount", "Amount", 60.0)];
};

impl Entry {
    fn spec(&self) -> ShaderSpec {
        let mut shader = String::new();
        for (at, param) in self.params.iter().enumerate() {
            let value = format!("u[{}].{}", 4 + at / 4, ["x", "y", "z", "w"][at % 4]);
            // Shaders think in shares and radians.
            let value = match param.unit {
                "%" => format!("({value} * 0.01)"),
                "°" => format!("({value} * 0.017453293)"),
                _ => format!("({value})"),
            };
            shader += &format!("#define p_{} {value}\n", param.id);
        }
        shader += self.body;
        shader += &main("effect");
        ShaderSpec {
            kind: self.kind,
            name: self.name,
            about: self.about,
            group: self.group,
            params: self.params,
            shader,
            passes: self.passes,
            blur: self.body.contains("blurred"),
        }
    }
}

pub(crate) fn main(function: &str) -> String {
    // What a texture of 8 bits would do anyway, so that the export does the same.
    format!("\nvoid main() {{ o_color = clamp({function}(v_uv), 0.0, 1.0); }}\n")
}

/// All picture effects, in the order in which they are offered.
pub fn picture_catalog() -> &'static [ShaderSpec] {
    static SPECS: OnceLock<Vec<ShaderSpec>> = OnceLock::new();
    SPECS.get_or_init(|| EFFECTS.iter().map(Entry::spec).collect())
}

pub fn transition_catalog() -> &'static [ShaderSpec] {
    static SPECS: OnceLock<Vec<ShaderSpec>> = OnceLock::new();
    SPECS.get_or_init(|| TRANSITIONS.iter().map(Entry::spec).collect())
}

pub fn picture_effect(kind: &str) -> Option<&'static ShaderSpec> {
    picture_catalog().iter().find(|spec| spec.kind == kind)
}

pub fn transition(kind: &str) -> Option<&'static ShaderSpec> {
    transition_catalog().iter().find(|spec| spec.kind == kind)
}

/// What is drawn besides effects. Both the window and the export need these.
#[derive(Clone, Debug, Serialize)]
pub struct Stages {
    pub place: String,
    pub blend: String,
    pub reduce: String,
    pub backdrop: String,
    /// Only for the window.
    pub screen: String,
}

const COMMON: &str = include_str!("../shaders/prelude/common.glsl");

/// Goes before every fragment shader in the window.
pub fn prelude() -> String {
    include_str!("../shaders/prelude/webgl.glsl").to_owned() + COMMON
}

/// The vertex shader in the window.
pub fn vertex() -> &'static str {
    include_str!("../shaders/prelude/webgl.vert")
}

pub fn stages() -> Stages {
    let whole = |body: &str| body.to_owned() + &main("stage");
    Stages {
        place: whole(include_str!("../shaders/stages/place.glsl")),
        blend: whole(include_str!("../shaders/stages/blend.glsl")),
        reduce: whole(include_str!("../shaders/stages/reduce.glsl")),
        backdrop: whole(include_str!("../shaders/stages/backdrop.glsl")),
        screen: whole(include_str!("../shaders/stages/screen.glsl")),
    }
}

/// The same for the export.
pub(crate) fn native_prelude() -> String {
    include_str!("../shaders/prelude/native.glsl").to_owned() + COMMON
}

pub(crate) fn native_vertex() -> &'static str {
    include_str!("../shaders/prelude/native.vert")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn everything_has_a_name_and_a_sentence() {
        assert!(picture_catalog().len() >= 35, "{}", picture_catalog().len());
        assert!(
            transition_catalog().len() >= 20,
            "{}",
            transition_catalog().len()
        );
        for list in [picture_catalog(), transition_catalog()] {
            let kinds: HashSet<_> = list.iter().map(|spec| spec.kind).collect();
            assert_eq!(kinds.len(), list.len());
            for spec in list {
                assert!(
                    spec.about.ends_with('.') && spec.about.len() < 90,
                    "{}",
                    spec.kind
                );
                assert!(spec.params.len() <= MOST_PARAMS);
                for param in spec.params {
                    assert!(param.min < param.max, "{}.{}", spec.kind, param.id);
                    assert_eq!(ShaderSpec::sanitize(param, param.default), param.default);
                    assert!(
                        spec.shader.matches(&format!("p_{}", param.id)).count() > 1,
                        "{} never uses {}",
                        spec.kind,
                        param.id
                    );
                }
            }
        }
    }

    /// The form for the export. `tests/webgl.rs` has a real browser compile the form for the window.
    #[test]
    fn every_shader_compiles() {
        let stages = stages();
        let mut shaders: Vec<(String, String)> = [
            ("place", stages.place),
            ("blend", stages.blend),
            ("reduce", stages.reduce),
            ("backdrop", stages.backdrop),
        ]
        .map(|(name, text)| (name.to_owned(), text))
        .into();
        for (folder, list) in [
            ("effect", picture_catalog()),
            ("transition", transition_catalog()),
        ] {
            shaders.extend(
                list.iter()
                    .map(|spec| (format!("{folder} {}", spec.kind), spec.shader.clone())),
            );
        }
        let mut wrong = Vec::new();
        for (name, text) in shaders {
            if let Err(error) = check(&(native_prelude() + &text)) {
                wrong.push(format!("{name}: {error}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    fn check(text: &str) -> Result<(), String> {
        let options = naga::front::glsl::Options::from(naga::ShaderStage::Fragment);
        let module = naga::front::glsl::Frontend::default()
            .parse(&options, text)
            .map_err(|error| error.emit_to_string(text))?;
        naga::valid::Validator::new(Default::default(), Default::default())
            .validate(&module)
            .map_err(|error| format!("{error:?}"))?;
        Ok(())
    }
}
