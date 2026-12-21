import type { ReactNode } from "react";
import { EmptyState } from "../components/ui/empty-state-clean";
import { Icon, type IconName } from "./icons";

interface Props {
  icon: IconName;
  title: string;
  text?: string;
  action?: ReactNode;
}

/** A pane with nothing in it yet: what is missing and, if there is one, the first step. */
export function Blank({ icon, title, text, action }: Props) {
  return (
    <EmptyState bare tall icon={<Icon name={icon} size={18} />} title={title} text={text} action={action} />
  );
}
