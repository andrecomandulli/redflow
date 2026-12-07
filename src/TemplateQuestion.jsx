import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/**
 * The small window a template with #{input:Question?} opens: Enter puts the answer in the
 * template, Escape (or clicking away) leaves the keyword as typed.
 *
 * Each question has a number. A hidden window can miss the "asked" event, so it also asks
 * for the current question whenever it's shown or focused, and answers say which question
 * they're for.
 */
export default function TemplateQuestion() {
  const [question, setQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const input = useRef(null);
  // The number of the question on screen, and whether it has been answered.
  const shown = useRef(null);
  const answered = useRef(true);

  useEffect(() => {
    document.body.classList.add("quick-add-body");
    const open = (asked) => {
      if (!asked) return;
      const [id, text] = asked;
      if (id !== shown.current) {
        shown.current = id;
        answered.current = false;
        setQuestion(text ?? "");
        setAnswer("");
      }
      setTimeout(() => input.current?.focus());
    };
    const check = () => invoke("template_question").then(open).catch(() => {});
    check();
    const stop = listen("template-question-open", (event) => open(event.payload));
    const away = () => send(null);
    const seen = () => document.visibilityState === "visible" && check();
    window.addEventListener("focus", check);
    window.addEventListener("blur", away);
    document.addEventListener("visibilitychange", seen);
    return () => {
      stop.then((unlisten) => unlisten());
      window.removeEventListener("focus", check);
      window.removeEventListener("blur", away);
      document.removeEventListener("visibilitychange", seen);
    };
  }, []);

  function send(value) {
    if (answered.current || shown.current === null) return;
    answered.current = true;
    invoke("answer_template_question", { id: shown.current, answer: value });
  }

  return (
    <form className="quick-add" onSubmit={(e) => { e.preventDefault(); send(answer); }}
      onKeyDown={(e) => e.key === "Escape" && send(null)}>
      <label className="question-label" htmlFor="question-answer">{question || "Your answer"}</label>
      <div className="quick-add-line">
        <input id="question-answer" ref={input} autoFocus className="title-input" value={answer}
          onChange={(e) => setAnswer(e.target.value)} />
        <button className="primary" type="submit">OK</button>
      </div>
      <div className="muted">Enter puts it in the template. Esc cancels.</div>
    </form>
  );
}
