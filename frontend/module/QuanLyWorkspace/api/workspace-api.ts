import { API_ORIGIN } from "@/utils/api-config";
import { getAuthHeaders } from "@/utils/auth-api";

// API quản trị workspace. Mọi kiểm tra quyền thực sự nằm ở backend; frontend chỉ ẩn/hiện chức năng.

export interface WorkspaceMe {
    workspace: { id: number; name: string; ownerAccountId: number };
    member: { id: number; accountId: number; email: string };
    role: { id: number; name: string; isOwner: boolean };
    permissions: string[];
}

export interface PermissionDef {
    code: string;
    group: string;
    description: string;
}

export interface Role {
    id: number;
    name: string;
    description: string | null;
    kind: "owner" | "sample" | "custom";
    templateCode: string | null;
    memberCount: number;
    permissions: string[];
    editable: boolean;
}

export interface Member {
    id: number;
    accountId: number;
    email: string;
    fullName: string | null;
    status: "hoatDong" | "biKhoa";
    joinedAt: string;
    isOwner: boolean;
    isSelf: boolean;
    role: { id: number; name: string } | null;
}

export interface Invitation {
    id: number;
    email: string;
    role: { id: number; name: string };
    status: "choXuLy" | "daChapNhan" | "daThuHoi" | "hetHan";
    expiresAt: string;
    createdAt: string;
}

export interface AuditEvent {
    id: number;
    actorId: number | null;
    actorEmail: string | null;
    action: string;
    objectType: string;
    objectId: string | null;
    detail: unknown;
    at: string;
}

export class ApiError extends Error {
    constructor(public status: number, message: string) {
        super(message);
    }
}

async function request<T>(path: string, init: RequestInit = {}, auth = true): Promise<T> {
    const headers: HeadersInit = auth
        ? { ...getAuthHeaders(), ...(init.headers || {}) }
        : { "Content-Type": "application/json", ...(init.headers || {}) };
    const res = await fetch(`${API_ORIGIN}${path}`, { ...init, headers });
    let body: { message?: string; data?: T } | null = null;
    try {
        body = await res.json();
    } catch {
        body = null;
    }
    if (!res.ok) {
        const msg =
            (body && typeof body.message === "string" && body.message !== "error" && body.message) ||
            (body && typeof body.data === "string" && (body.data as string)) ||
            `Lỗi ${res.status}`;
        throw new ApiError(res.status, msg);
    }
    return (body?.data ?? null) as T;
}

const json = (value: unknown): RequestInit => ({ body: JSON.stringify(value) });

export const workspaceApi = {
    me: () => request<WorkspaceMe>("/api/workspace/me"),
    permissions: () => request<PermissionDef[]>("/api/workspace/permissions"),

    roles: () => request<Role[]>("/api/workspace/roles"),
    createRole: (r: { name: string; description?: string; permissions: string[] }) =>
        request<Role>("/api/workspace/roles", { method: "POST", ...json(r) }),
    updateRole: (id: number, r: { name?: string; description?: string; permissions?: string[] }) =>
        request<Role>(`/api/workspace/roles/${id}`, { method: "PUT", ...json(r) }),
    deleteRole: (id: number) => request<null>(`/api/workspace/roles/${id}`, { method: "DELETE" }),

    members: () => request<Member[]>("/api/workspace/members"),
    assignRole: (memberId: number, roleId: number) =>
        request<null>(`/api/workspace/members/${memberId}/role`, { method: "PUT", ...json({ roleId }) }),
    deactivate: (memberId: number) =>
        request<null>(`/api/workspace/members/${memberId}/deactivate`, { method: "POST" }),
    activate: (memberId: number) =>
        request<null>(`/api/workspace/members/${memberId}/activate`, { method: "POST" }),

    invitations: () => request<Invitation[]>("/api/workspace/invitations"),
    invite: (email: string, roleId: number) =>
        request<{ id: number; email: string; inviteUrl: string; expiresAt: string }>(
            "/api/workspace/invitations",
            { method: "POST", ...json({ email, roleId }) },
        ),
    revokeInvitation: (id: number) =>
        request<null>(`/api/workspace/invitations/${id}`, { method: "DELETE" }),

    transferOwnership: (targetMemberId: number, previousOwnerRoleId: number, password: string) =>
        request<null>("/api/workspace/ownership/transfer", {
            method: "POST",
            ...json({ targetMemberId, previousOwnerRoleId, password }),
        }),

    audit: (page = 0, size = 50) =>
        request<{ content: AuditEvent[]; totalPages: number; page: number }>(
            `/api/workspace/audit?page=${page}&size=${size}`,
        ),

    // Công khai: chỉ gửi token lời mời, không gửi workspace/vai trò.
    invitationPreview: (token: string) =>
        request<{ email: string; workspaceName: string; roleName: string; expiresAt: string }>(
            "/api/auth/invitation-preview",
            { method: "POST", ...json({ token }) },
            false,
        ),
    acceptInvitation: (token: string, matKhau: string, hoTen: string, dienThoai: string) =>
        request<unknown>(
            "/api/auth/accept-invitation",
            { method: "POST", ...json({ token, matKhau, hoTen, dienThoai }) },
            false,
        ),
};
