import {Bird} from 'lucide-react';
import {cn} from '@/lib/utils';

/** Hato (鳩): the carrier pigeon. */
export function LogoMark({className}: {className?: string}) {
	return (
		<span aria-hidden className={cn('grid size-6 place-items-center rounded-md bg-raised', className)}>
			<Bird className="size-[62%] text-tn-blue" strokeWidth={2.2} />
		</span>
	);
}
