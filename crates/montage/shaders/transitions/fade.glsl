vec4 effect(vec2 uv) {
  return mix(old_picture(uv), new_picture(uv), clamp(progress, 0.0, 1.0));
}
