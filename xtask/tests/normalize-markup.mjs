// Normalize generated KaTeX markup only, not arbitrary HTML or CSS.
export function normalizeMarkup(markup) {
    return markup.replace(/style="([^"]*)"/g, (_, style) => {
        const declarations = style.split(';').map(s => s.trim()).filter(Boolean).sort();
        return `style="${declarations.join(';')}${style.trimEnd().endsWith(';') ? ';' : ''}"`;
    }).replace(/<([a-zA-Z0-9]+)([^>]*)>/g, (_, tag, attributes) => {
        const attrs = [...attributes.matchAll(/([^\s"'=<>]+)\s*=\s*"([^"]*)"/g)]
            .map(m => [m[1], m[2]]).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);
        return `<${tag}${attrs.map(([k, v]) => ` ${k}="${v}"`).join('')}${attributes.trimEnd().endsWith('/') ? '/' : ''}>`;
    });
}
