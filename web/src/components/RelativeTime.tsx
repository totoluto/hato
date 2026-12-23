import {formatDateTime, relativeTime} from '@/lib/utils';

export function RelativeTime({unix, className}: {unix?: number | null; className?: string}) {
	if (unix == null) return <span className={className}>—</span>;
	return <time dateTime={new Date(unix * 1000).toISOString()} title={formatDateTime(unix)} className={className}>{relativeTime(unix)}</time>;
}
