export type Unix = number;

export type DayStat = {day: string; sent: number; failed: number; unregistered: number; rateLimited: number};
export type ApnsStatus = {lastOkAt: Unix | null; lastError: string | null; lastErrorAt: Unix | null};
export type ApnsKey = {keyId: string; teamId: string};

export type Overview = {
	totals: {sent: number; failed: number; unregistered: number; rateLimited: number};
	activeTickets: number;
	days: DayStat[];
	apps: {id: number; name: string; bundleId: string; enabled: boolean; sent: number; failed: number; activeTickets: number}[];
	apns: {configured: ApnsKey | null; status: ApnsStatus};
};

export type AppInput = {
	bundleId: string; name: string; allowProduction: boolean; allowSandbox: boolean; bannerTitle: string; bannerBody: string;
	ticketLimitHour: number; appLimitMinute: number; attestRequired: boolean; enabled: boolean;
};
export type App = AppInput & {id: number; createdAt: Unix; sent7d: number; activeTickets: number};

export const TICKET_STATUSES = ['active', 'expired', 'revoked', 'unregistered'] as const;
export type TicketStatus = (typeof TICKET_STATUSES)[number];
export type Ticket = {
	cursor: number; id: string; appId: number; appName: string; environment: 'production' | 'sandbox'; issuedAt: Unix; expiresAt: Unix;
	lastUsedAt: Unix | null; pushCount: number; status: TicketStatus;
};

export const DELIVERY_RESULTS = ['sent', 'rejected', 'unregistered', 'failed'] as const;
export type DeliveryResult = (typeof DELIVERY_RESULTS)[number];
export type Delivery = {
	id: number; createdAt: Unix; appId: number; appName: string; ticketId: string; payloadSize: number;
	result: DeliveryResult; reason: string | null; latencyMs: number | null;
};
export type Deliveries = {items: Delivery[]; counts: {sent: number; failed: number; unregistered: number; rateLimited: number}};

export type Settings = {alertWebhookUrl: string | null; alertFormat: 'discord' | 'ntfy' | 'json'; deliveryRetentionDays: number};
export type SettingsView = {settings: Settings; apns: ApnsKey | null; ticketKeyId: string; ticketKeys: number; publicUrl: string};
export type Session = {id: string; createdAt: Unix; lastSeenAt: Unix; userAgent: string | null; current: boolean};
export type TotpSetup = {secret: string; otpauthUrl: string; qr: string[]};
