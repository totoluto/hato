import type {LucideIcon} from 'lucide-react';
import {Inbox} from 'lucide-react';

export function EmptyState({icon: Icon = Inbox, title, description, action}: {icon?: LucideIcon; title: string; description?: React.ReactNode; action?: React.ReactNode}) {
	return (
		<div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-border-strong px-6 py-12 text-center">
			<Icon aria-hidden className="size-8 text-muted-foreground" />
			<p className="font-medium text-foreground">{title}</p>
			{description && <p className="max-w-md text-sm text-muted-foreground">{description}</p>}
			{action && <div className="mt-2">{action}</div>}
		</div>
	);
}
