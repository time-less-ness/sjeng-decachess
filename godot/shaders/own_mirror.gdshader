// A piece with its own colours, for the picture of the reflections. See mirror.gdshaderinc.
shader_type spatial;
render_mode unshaded, shadows_disabled;

#include "res://shaders/mirror.gdshaderinc"

uniform vec4 color : source_color = vec4(1.0);
uniform sampler2D picture : source_color, hint_default_white;
// Also the colours of the points.
uniform bool by_points = false;
// Of the piece, in squares.
uniform float height = 1.0;
// For the second picture, which has green in the red channel.
uniform bool tint = false;

varying float at;
varying vec3 normal;

void vertex() {
	at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).y / height;
	normal = mat3(MODEL_MATRIX) * NORMAL;
}

void fragment() {
	vec3 c = color.rgb * texture(picture, UV).rgb;
	if (by_points) {
		c *= COLOR.rgb;
	}
	// Only the sides are well seen in the board.
	c *= 0.7 + 0.3 * abs(normalize(normal).y);
	c = mix(c * 12.92, 1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
	ALBEDO = to_linear(mirror_code(tint ? c.ggg : c, at));
}
