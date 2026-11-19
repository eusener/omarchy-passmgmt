// Turns a .dc.html artboard (as written for the mockups) into static HTML,
// using the data-props defaults. Handles {{path}}, <sc-for> and <sc-if>.
const fs = require('fs');
const [src, out] = process.argv.slice(2);
const html = fs.readFileSync(src, 'utf8');

const scriptMatch = html.match(/<script type="text\/x-dc" data-dc-script data-props='([^']*)'>([\s\S]*?)<\/script>/);
const props = JSON.parse(scriptMatch[1].replace(/&amp;/g, '&').replace(/&#39;/g, "'"));
const defaults = {};
for (const [k, v] of Object.entries(props)) if (!k.startsWith('$')) defaults[k] = v.default;
class DCLogic { constructor(p) { this.props = p; this.state = {}; } }
const Component = new Function('DCLogic', scriptMatch[2] + '\nreturn Component;')(DCLogic);
const vals = new Component(defaults).renderVals();

const lookup = (scope, path) => path.trim().split('.').reduce((o, k) => (o == null ? undefined : o[k]), scope);
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');

function render(tpl, scope) {
  // sc-for (not nested in each other in these mockups)
  tpl = tpl.replace(/<sc-for list="\{\{([^}]+)\}\}" as="(\w+)"[^>]*>([\s\S]*?)<\/sc-for>/g, (_, list, as, body) =>
    (lookup(scope, list) || []).map((it, i) => render(body, { ...scope, [as]: it, $index: i })).join(''));
  tpl = tpl.replace(/<sc-if value="\{\{([^}]+)\}\}"[^>]*>([\s\S]*?)<\/sc-if>/g, (_, cond, body) =>
    lookup(scope, cond) ? render(body, scope) : '');
  return tpl.replace(/\{\{([^}]+)\}\}/g, (_, p) => {
    const v = lookup(scope, p);
    return v === undefined ? '' : esc(v);
  });
}

const body = html.match(/<x-dc>([\s\S]*?)<\/x-dc>/)[1];
const helmet = (body.match(/<helmet>([\s\S]*?)<\/helmet>/) || [, ''])[1];
const content = body.replace(/<helmet>[\s\S]*?<\/helmet>/, '');
const title = (html.match(/<title>([^<]*)<\/title>/) || [, ''])[1];
fs.writeFileSync(out, `<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><title>${title}</title>${helmet}</head><body>${render(content, vals)}</body></html>`);
