import {Table, TableBody, TableCell, TableHead, TableHeader, TableRow} from '@/components/ui/table';
import {Skeleton} from '@/components/ui/skeleton';
import {cn} from '@/lib/utils';

export type Column<T> = {header: React.ReactNode; cell: (row: T) => React.ReactNode; className?: string};

export function DataTable<T>({columns, rows, rowKey, onRowClick, loading, empty, selected}: {
	columns: Column<T>[];
	rows?: T[];
	rowKey: (row: T) => string;
	onRowClick?: (row: T) => void;
	loading?: boolean;
	empty?: React.ReactNode;
	selected?: string;
}) {
	if (!loading && rows?.length === 0 && empty) return <>{empty}</>;
	return (
		<div className="overflow-x-auto rounded-lg border bg-card">
			<Table>
				<TableHeader>
					<TableRow className="hover:bg-transparent">
						{columns.map((c, i) => <TableHead key={i} className={cn('h-9 text-xs font-medium tracking-wide text-muted-foreground uppercase', c.className)}>{c.header}</TableHead>)}
					</TableRow>
				</TableHeader>
				<TableBody>
					{loading && !rows && Array.from({length: 4}, (_, i) => (
						<TableRow key={i}>{columns.map((_, j) => <TableCell key={j}><Skeleton className="h-4 w-full max-w-32" /></TableCell>)}</TableRow>
					))}
					{rows?.map((row) => {
						const key = rowKey(row);
						return (
							<TableRow
								key={key}
								data-state={selected === key ? 'selected' : undefined}
								className={cn(onRowClick && 'cursor-pointer', 'data-[state=selected]:bg-accent')}
								tabIndex={onRowClick ? 0 : undefined}
								onClick={onRowClick && (() => onRowClick(row))}
								onKeyDown={onRowClick && ((e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), onRowClick(row)))}
							>
								{columns.map((c, i) => <TableCell key={i} className={cn('py-2.5', c.className)}>{c.cell(row)}</TableCell>)}
							</TableRow>
						);
					})}
				</TableBody>
			</Table>
		</div>
	);
}

export function Pager({page, size, total, onPage}: {page: number; size: number; total: number; onPage: (p: number) => void}) {
	const pages = Math.max(1, Math.ceil(total / size));
	if (total <= size) return null;
	return (
		<div className="mt-3 flex items-center justify-between text-xs text-muted-foreground">
			<span>{page * size + 1}–{Math.min(total, (page + 1) * size)} of {total}</span>
			<div className="flex gap-1">
				<button className="rounded-md border px-2.5 py-1 hover:bg-accent disabled:opacity-40" disabled={page === 0} onClick={() => onPage(page - 1)}>Previous</button>
				<button className="rounded-md border px-2.5 py-1 hover:bg-accent disabled:opacity-40" disabled={page + 1 >= pages} onClick={() => onPage(page + 1)}>Next</button>
			</div>
		</div>
	);
}
