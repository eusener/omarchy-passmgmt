#version 440
// Fundo de ponta a ponta: a porta de cofre (src/images/vault.jpg, em tons de
// cinza) tingida entre duas cores do tema, com a luz ambiente que vem de cima à
// esquerda, a mesma direção da borda especular do vidro (glass.frag). A saída
// nunca passa de `lowColor` e `highColor`, que Tokens.js escolhe para o texto
// manter o contraste. Compilado por desktop/bin/shaders.

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 itemSize;    // tamanho do fundo em px
    vec2 hub;         // onde fica o centro do volante, em px
    float span;       // altura da imagem na tela, em px
    float relief;     // 0 a 1: força do desenho da porta
    float light;      // 0 a 1: força da luz ambiente
    float cover;      // opacidade do fundo (menor no vidro)
    vec4 lowColor;    // sombra
    vec4 highColor;   // luz
};

layout(binding = 1) uniform sampler2D source;

void main() {
    vec2 px = qt_TexCoord0 * itemSize;
    vec2 uv = 0.5 + (px - hub) / (span * vec2(1.6, 1.0));
    float metal = smoothstep(0.24, 0.80, texture(source, clamp(uv, 0.0, 1.0)).r);
    // Fora da imagem continua a parede lisa.
    vec2 past = max(abs(uv - 0.5) - 0.40, 0.0) / 0.10;
    float wall = clamp(max(past.x, past.y), 0.0, 1.0);
    metal = mix(metal, 0.50, smoothstep(0.0, 1.0, wall));

    // Luz ambiente: uma fonte larga fora do canto e um rebatimento fraco embaixo.
    float unit = max(itemSize.x, itemSize.y);
    float key = exp(-pow(length(px - itemSize * vec2(0.10, -0.12)) / (unit * 0.62), 2.0));
    float bounce = exp(-pow(length(px - itemSize * vec2(1.02, 1.05)) / (unit * 0.42), 2.0));
    float lit = 0.26 + light * (1.05 * key + 0.22 * bounce);

    float v = mix(0.42, metal, relief) * lit;
    // Granulado de menos de um nível, contra faixas no degradê.
    float noise = fract(sin(dot(floor(gl_FragCoord.xy), vec2(12.9898, 78.233))) * 43758.5453);
    vec3 col = mix(lowColor.rgb, highColor.rgb, clamp(v, 0.0, 1.0)) + (noise - 0.5) / 255.0;
    fragColor = vec4(col, 1.0) * cover * qt_Opacity;
}
