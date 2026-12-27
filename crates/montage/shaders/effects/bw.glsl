vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  // Like a coloured glass in front of black and white film.
  vec3 filter_color = p_filter < 0.5 ? vec3(0.2126, 0.7152, 0.0722)
    : p_filter < 1.5 ? vec3(0.75, 0.25, 0.0)
    : p_filter < 2.5 ? vec3(0.1, 0.85, 0.05)
    : vec3(0.05, 0.25, 0.7);
  float grey = dot(rgb, filter_color);
  grey = mix(grey, grey * grey * (3.0 - 2.0 * grey), p_contrast);
  return covered(mix(rgb, vec3(grey), p_amount), c.a);
}
