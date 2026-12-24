// Stands in for the wasm module: records what the element does with the viewer.
export const viewers = [];
export default async function init() {}

export class Viewer {
  static async create() { const v = new Viewer(); viewers.push(v); return v; }
  log = [];
  model = null;
  freed = false;
  #check() { if (this.freed) throw new Error('used after free'); }
  load_ldconfig() { this.#check(); }
  add_file() { this.#check(); }
  mark_absent() { this.#check(); }
  // a model text of the form "name needs:part" asks for `part` once
  load_model(text) {
    this.#check();
    const [name, need] = text.split(' needs:');
    if (need && !this.log.includes(`asked ${name}`)) { this.log.push(`asked ${name}`); return [need]; }
    this.model = name; this.log.push(`model ${name}`); return [];
  }
  open_archive(bytes) { this.#check(); const text = new TextDecoder().decode(bytes); this.log.push('open'); return text === 'empty' ? undefined : text; }
  apply_archive() { this.#check(); this.log.push('apply'); return true; }
  set_stage(name) { this.#check(); this.log.push(`stage ${name}`); return true; }
  load_scene(text) { this.#check(); this.log.push(`scene ${text}`); }
  load_timeline(text) { this.#check(); this.log.push(`timeline ${text}`); }
  parts() { return this.model ? 1 : 0; }
  step_count() { return this.model ? 1 : 0; }
  backend() { return 'fake'; }
  render() { this.#check(); this.renders = (this.renders ?? 0) + 1; }
  resize() { this.#check(); }
  playing() { return false; }
  set_quality(name) { this.#check(); this.log.push(`quality ${name}`); return ['quality', 'balanced', 'eco'].includes(name); }
  frame_rate() { return 0; }
  needs_frame() { return false; }
  play() { this.log.push('play'); }
  free() { this.freed = true; }
}
