#version 330

in vec2 fragTexCoord;
in vec4 fragColor;

uniform sampler2D texture0;
uniform vec4 colDiffuse;
uniform float alphaCutoff;

out vec4 finalColor;

void main()
{
    vec4 texelColor = texture(texture0, fragTexCoord);
    float cutoff = alphaCutoff > 0.0 ? alphaCutoff : 0.1;
    if (texelColor.a < cutoff) discard;
    finalColor = texelColor * colDiffuse * fragColor;
}
