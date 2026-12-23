// The line around a piece for the picture of the reflections. See mirror.gdshaderinc.
shader_type spatial;
render_mode unshaded, shadows_disabled, cull_front;

#define MIRROR
#include "res://shaders/outline.gdshaderinc"
