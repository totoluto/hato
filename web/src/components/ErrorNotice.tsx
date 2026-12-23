import {AlertTriangle} from 'lucide-react';

export function ErrorNotice({error}: {error: unknown}) {
	return (
		<div role="alert" className="flex gap-3 rounded-lg border border-tn-red/30 bg-tn-red/10 p-3 text-sm">
			<AlertTriangle aria-hidden className="mt-0.5 size-4 shrink-0 text-tn-red" />
			<p className="min-w-0 text-tn-red">{error instanceof Error ? error.message : 'Something went wrong.'}</p>
		</div>
	);
}
