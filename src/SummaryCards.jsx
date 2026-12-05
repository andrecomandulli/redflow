/** Counts across all tasks. Overdue and Upcoming tasks are also counted in Active. */
export default function SummaryCards({ tasks, today, week }) {
  const open = tasks.filter((t) => !t.done);
  const overdue = open.filter((t) => t.due_date && t.due_date < today).length;
  const cards = [
    ["Active", open.length],
    ["Completed today", tasks.filter((t) => t.done && t.completed_on === today).length],
    ["Overdue", overdue, overdue > 0 ? "overdue" : ""],
    ["Upcoming", open.filter((t) => t.due_date > today).length],
    ["Done this week", week.total, "", `Last week ${week.lastTotal}`],
  ];

  return (
    <dl className="summary" aria-label="Task summary">
      {cards.map(([label, count, className, note]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd className={className}>{count}</dd>
          {note && <dd className="summary-note">{note}</dd>}
        </div>
      ))}
    </dl>
  );
}
