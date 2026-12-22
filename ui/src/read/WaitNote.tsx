import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

/** The seconds left until `until` (`Date.now()` time), rounded up. */
function secondsLeft(until: number): number {
  return Math.max(0, Math.ceil((until - Date.now()) / 1000));
}

/** A countdown for a wait the model provider asked for (a rate limit); nothing once it is over. */
export function WaitNote({ until }: { until: number }) {
  const { t } = useTranslation();
  const [left, setLeft] = useState(() => secondsLeft(until));
  // A new wait starts the count again from its own length.
  const [counting, setCounting] = useState(until);
  if (counting !== until) {
    setCounting(until);
    setLeft(secondsLeft(until));
  }
  useEffect(() => {
    const timer = setInterval(() => setLeft(secondsLeft(until)), 1000);
    return () => clearInterval(timer);
  }, [until]);
  if (left === 0) return null;
  return (
    <div className="notice" role="status">
      <p>{t("translate.waiting", { seconds: left })}</p>
    </div>
  );
}
