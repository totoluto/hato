import {useId} from 'react';
import {Label} from '@/components/ui/label';
import {cn} from '@/lib/utils';

export function Field({label, hint, children, className}: {label: string; hint?: React.ReactNode; children: (id: string) => React.ReactNode; className?: string}) {
	const id = useId();
	return (
		<div className={cn('grid content-start gap-1.5', className)}>
			<Label htmlFor={id} className="text-xs text-dim">{label}</Label>
			{children(id)}
			{hint && <p className="text-xs text-muted-foreground">{hint}</p>}
		</div>
	);
}
