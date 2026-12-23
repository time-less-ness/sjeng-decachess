// Paints nothing, but hides what is behind it from the transparent things that come later.
// A piece that fades wears it, so that one sees only its front.
shader_type spatial;
render_mode unshaded, shadows_disabled, depth_draw_always;

void vertex() {
	// The same way of computing as for the piece, or the depths are not equal.
}

void fragment() {
	ALBEDO = vec3(0.0);
	ALPHA = 0.0;
}
