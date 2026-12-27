#version 450 core
layout(location = 0) out vec2 v_uv;
void main() {
  int corner = int(gl_VertexIndex);
  v_uv = vec2(float((corner << 1) & 2), float(corner & 2));
  gl_Position = vec4(v_uv.x * 2.0 - 1.0, 1.0 - v_uv.y * 2.0, 0.0, 1.0);
}
