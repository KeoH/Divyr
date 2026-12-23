#version 330

#define MAX_SWAPS 8

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec4 colDiffuse;
uniform int swapCount;
uniform vec4 srcColors[MAX_SWAPS];
uniform vec4 dstColors[MAX_SWAPS];

out vec4 finalColor;

void main()
{
    vec4 texel = texture(texture0, fragTexCoord);
    if (texel.a < 0.05) discard;
    vec3 rgb = texel.rgb;
    for (int i = 0; i < MAX_SWAPS; i++) {
        if (i >= swapCount) break;
        if (distance(rgb, srcColors[i].rgb) < 0.04) {
            rgb = dstColors[i].rgb;
            break;
        }
    }
    finalColor = vec4(rgb, texel.a) * colDiffuse * fragColor;
}
