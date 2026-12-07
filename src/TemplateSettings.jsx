import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** The Templates settings kept on this PC (on/off, emoji, app lists), kept up to date. */
export function useTemplateSettings(onError) {
  const [settings, setSettings] = useState(null);
  useEffect(() => {
    invoke("template_settings").then(setSettings).catch((e) => onError(String(e)));
    const stop = listen("template-settings-changed", (event) => setSettings(event.payload));
    return () => { stop.then((unlisten) => unlisten()); };
  // Loaded once; onError may be a new function each time the page draws.
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // Saves changes and gives back what was kept; a problem comes back as an error.
  const save = async (changes) => {
    const saved = await invoke("set_template_settings", { settings: { ...settings, ...changes } });
    setSettings(saved);
    return saved;
  };
  return [settings, save];
}

/** The on/off switch for templates on this PC. */
export function TemplatesSwitch({ on, onChange }) {
  return (
    <button type="button" className="quiet template-switch" role="switch" aria-checked={on} onClick={() => onChange(!on)}
      title="Turns templates and emoji on or off on this PC. The tray menu can do it too.">
      <span className="switch-track" aria-hidden="true"><span className="switch-knob" /></span>
      {on ? "Templates on" : "Templates off"}
    </button>
  );
}

/** When a typed keyword turns into its template. The names match expander::TRIGGERS. */
export const TRIGGERS = [
  ["instant", "As soon as its keyword is typed"],
  ["ctrl+space", "After the keyword, when I press Ctrl+Space"],
  ["shift+space", "After the keyword, when I press Shift+Space"],
  ["space", "After the keyword, when I press Space"],
  ["tab", "After the keyword, when I press Tab"],
];

/** "Ctrl+Space", or "" when templates go in as soon as they're typed. */
export function triggerName(trigger) {
  return { "ctrl+space": "Ctrl+Space", "shift+space": "Shift+Space", space: "Space", tab: "Tab" }[trigger] ?? "";
}

const lines = (text) => text.split("\n").map((s) => s.trim()).filter(Boolean);

/** One app list: one app per line. */
function AppList({ id, label, hint, text, onText }) {
  return (
    <div className="template-apps">
      <label htmlFor={id}>{label}</label>
      <textarea id={id} rows={4} value={text} onChange={(e) => onText(e.target.value)}
        placeholder="One app per line, like KeePass.exe" aria-describedby={`${id}-hint`} />
      <div id={`${id}-hint`} className="muted template-hint">{hint}</div>
    </div>
  );
}

/** Emoji and the app lists. Saved with Save; Close leaves them as they were. */
export function SettingsCard({ settings, onSave, onClose }) {
  const [trigger, setTrigger] = useState(settings.trigger ?? "instant");
  const [emoji, setEmoji] = useState(settings.emoji);
  const [left, setLeft] = useState(settings.left);
  const [right, setRight] = useState(settings.right);
  const [offIn, setOffIn] = useState(settings.offIn.join("\n"));
  const [emojiOffIn, setEmojiOffIn] = useState(settings.emojiOffIn.join("\n"));
  const [problem, setProblem] = useState("");
  const [status, setStatus] = useState("");

  async function save(event) {
    event.preventDefault();
    setProblem("");
    try {
      const saved = await onSave({ trigger, emoji, left, right, offIn: lines(offIn), emojiOffIn: lines(emojiOffIn) });
      setOffIn(saved.offIn.join("\n"));
      setEmojiOffIn(saved.emojiOffIn.join("\n"));
      setLeft(saved.left);
      setRight(saved.right);
      setStatus("Saved.");
    } catch (e) {
      setProblem(String(e));
      setStatus("");
    }
  }

  const edited = (set) => (value) => { set(value); setStatus(""); };

  return (
    <form className="card template-import template-settings" aria-label="Template settings" onSubmit={save}>
      <h2>Template settings on this PC</h2>
      <div className="template-apps">
        <label htmlFor="template-trigger">Put a template in</label>
        <select id="template-trigger" value={trigger} onChange={(e) => edited(setTrigger)(e.target.value)}
          aria-describedby="template-trigger-hint">
          {TRIGGERS.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
        </select>
        <div id="template-trigger-hint" className="muted template-hint">
          {trigger === "instant"
            ? "Keywords can't start the same way, like /sig and /sig2: the shorter one goes in first."
            : `Type a keyword, then press ${triggerName(trigger)}. Keywords may start the same way, like /sig and /sig2. If nothing matches, ${triggerName(trigger)} works as usual. Emoji still go in as soon as they're typed.`}
        </div>
      </div>
      <label className="template-check">
        <input type="checkbox" checked={emoji} onChange={(e) => edited(setEmoji)(e.target.checked)} />
        Emoji: type a name like <code className="template-key">{left || ":"}thumbs_up{right || ":"}</code> for 👍
      </label>
      {emoji && (
        <div className="template-fields">
          <label>Before the name
            <input className="template-delimiter" value={left} maxLength={5} onChange={(e) => edited(setLeft)(e.target.value)} />
          </label>
          <label>After the name
            <input className="template-delimiter" value={right} maxLength={5} onChange={(e) => edited(setRight)(e.target.value)} />
          </label>
        </div>
      )}
      <AppList id="templates-off-in" label="Apps where templates stay off"
        hint="Nothing is swapped in while you type in these apps. * stands for any letters."
        text={offIn} onText={edited(setOffIn)} />
      {emoji && (
        <AppList id="emoji-off-in" label="Apps where emoji stay off"
          hint="Templates still work in these apps; emoji names stay as typed."
          text={emojiOffIn} onText={edited(setEmojiOffIn)} />
      )}
      {problem && <div className="template-problem" role="alert">{problem}</div>}
      <div className="row">
        <button className="primary" type="submit">Save</button>
        <button className="quiet" type="button" onClick={onClose}>Close</button>
        <span className="muted" role="status">{status}</span>
      </div>
    </form>
  );
}

/** Every emoji name, from the emojilib list, the way Redflow reads it. */
async function loadEmoji() {
  const list = (await import("emojilib")).default;
  return Object.entries(list).map(([emoji, names]) => ({
    emoji,
    name: names[0].trim().toLowerCase().replace(/[ -]/g, "_"),
    words: names.join(" ").toLowerCase(),
  }));
}

const SHOWN = 120;

/** Find an emoji's name; clicking one copies its name, ready to type. */
export function EmojiCard({ settings, onClose }) {
  const [all, setAll] = useState(null);
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState("");
  useEffect(() => { loadEmoji().then(setAll).catch(() => setAll([])); }, []);

  const q = query.trim().toLowerCase().replace(/[ -]/g, "_");
  const found = !all ? [] : !q ? all
    : [...all.filter((e) => e.name.startsWith(q)), ...all.filter((e) => !e.name.startsWith(q) && (e.name.includes(q) || e.words.includes(query.trim().toLowerCase())))];
  const code = (e) => `${settings.left}${e.name}${settings.right}`;

  async function copy(e) {
    try {
      await navigator.clipboard.writeText(code(e));
      setStatus(`Copied ${code(e)}`);
    } catch {
      setStatus(`Type ${code(e)}`);
    }
  }

  return (
    <section className="card template-import template-emoji" aria-label="Emoji">
      <h2>Emoji</h2>
      <p className="muted template-hint">
        {settings.emoji
          ? <>Type an emoji's name between {settings.left} and {settings.right} in any app, like {settings.left}thumbs_up{settings.right}. Click one to copy its name.</>
          : <>Emoji are off. Turn them on in Settings, then type a name like :thumbs_up: in any app.</>}
      </p>
      <input type="search" aria-label="Find an emoji" placeholder="Find an emoji (smile, heart, cat…)"
        value={query} onChange={(e) => setQuery(e.target.value)} autoFocus />
      {!all ? <div className="muted">Loading emoji…</div> : (
        <ul className="emoji-grid" aria-label="Emoji found">
          {found.slice(0, SHOWN).map((e) => (
            <li key={e.emoji}>
              <button type="button" className="quiet" onClick={() => copy(e)} title={`Copy ${code(e)}`}>
                <span className="emoji-glyph" aria-hidden="true">{e.emoji}</span>
                <span className="emoji-name">{code(e)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {all && found.length === 0 && <div className="muted">No emoji match.</div>}
      {found.length > SHOWN && <div className="muted">Showing {SHOWN} of {found.length}. Type more to narrow it down.</div>}
      <div className="row">
        <button className="quiet" type="button" onClick={onClose}>Close</button>
        <span className="muted" role="status">{status}</span>
      </div>
    </section>
  );
}
