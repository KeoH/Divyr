#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec4 colDiffuse;
uniform vec4 flashColor;
uniform float flashAmount;

out vec4 finalColor;

void main()
{
    vec4 texel = texture(texture0, fragTexCoord) * colDiffuse * fragColor;
    if (texel.a < 0.05) discard;
    float amt = clamp(flashAmount, 0.0, 1.0);
    vec3 rgb = mix(texel.rgb, flashColor.rgb, amt);
    finalColor = vec4(rgb, texel.a);
}
