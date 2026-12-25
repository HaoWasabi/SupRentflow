"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Can } from "@/components/can";
import { useCan, useIsOwner, usePermissionStore } from "@/zustand/permission-store";
import {
    workspaceApi,
    type AuditEvent,
    type Invitation,
    type Member,
    type PermissionDef,
    type Role,
} from "../api/workspace-api";

// Giao diện quản trị workspace. Nút bị ẩn khi thiếu quyền chỉ để dễ dùng:
// backend vẫn từ chối mọi thao tác không hợp lệ (kể cả nâng quyền) và trả thông báo lỗi.

function useAsync() {
    const [error, setError] = useState<string | null>(null);
    const [info, setInfo] = useState<string | null>(null);
    const run = useCallback(async (fn: () => Promise<unknown>, ok?: string) => {
        setError(null);
        setInfo(null);
        try {
            await fn();
            if (ok) setInfo(ok);
            return true;
        } catch (e) {
            setError((e as Error).message);
            return false;
        }
    }, []);
    return { error, info, run };
}

function Notice({ error, info }: { error: string | null; info: string | null }) {
    if (error) return <p className="text-sm text-red-600" role="alert">{error}</p>;
    if (info) return <p className="text-sm text-green-700" role="status">{info}</p>;
    return null;
}

const STATUS_LABEL: Record<string, string> = {
    hoatDong: "Hoạt động",
    biKhoa: "Đã khóa",
    choXuLy: "Đang chờ",
    daChapNhan: "Đã nhận",
    daThuHoi: "Đã thu hồi",
    hetHan: "Hết hạn",
};

// ============================================================================
// Thành viên
// ============================================================================

function MembersTab({ roles, reloadRoles }: { roles: Role[]; reloadRoles: () => void }) {
    const [members, setMembers] = useState<Member[]>([]);
    const { error, info, run } = useAsync();
    const canAssign = useCan("workspace.members.role.assign");
    const canDeactivate = useCan("workspace.members.deactivate");
    const isOwner = useIsOwner();
    const assignable = roles.filter((r) => r.kind !== "owner");

    const load = useCallback(() => run(async () => setMembers(await workspaceApi.members())), [run]);
    useEffect(() => {
        void load();
    }, [load]);

    const [transferTo, setTransferTo] = useState<number | null>(null);
    const [transferRole, setTransferRole] = useState<number | "">("");
    const [password, setPassword] = useState("");

    return (
        <Card>
            <CardHeader>
                <CardTitle>Thành viên</CardTitle>
                <CardDescription>
                    Vai trò Chủ sở hữu chỉ đổi được qua chuyển quyền sở hữu. Thay đổi vai trò có hiệu lực ngay ở request kế tiếp.
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-3">
                <Notice error={error} info={info} />
                <div className="overflow-x-auto">
                    <table className="w-full text-sm">
                        <thead>
                            <tr className="text-left border-b">
                                <th className="py-2 pr-2">Email</th>
                                <th className="py-2 pr-2">Họ tên</th>
                                <th className="py-2 pr-2">Vai trò</th>
                                <th className="py-2 pr-2">Trạng thái</th>
                                <th className="py-2">Thao tác</th>
                            </tr>
                        </thead>
                        <tbody>
                            {members.map((m) => (
                                <tr key={m.id} className="border-b align-middle">
                                    <td className="py-2 pr-2">{m.email}{m.isSelf && <Badge className="ml-2" variant="secondary">Bạn</Badge>}</td>
                                    <td className="py-2 pr-2">{m.fullName}</td>
                                    <td className="py-2 pr-2">
                                        {canAssign && !m.isOwner && !m.isSelf ? (
                                            <select
                                                aria-label={`Vai trò của ${m.email}`}
                                                className="border rounded px-2 py-1"
                                                value={m.role?.id ?? ""}
                                                onChange={(e) =>
                                                    run(async () => {
                                                        await workspaceApi.assignRole(m.id, Number(e.target.value));
                                                        await load();
                                                        reloadRoles();
                                                    }, "Đã đổi vai trò")
                                                }
                                            >
                                                {assignable.map((r) => (
                                                    <option key={r.id} value={r.id}>{r.name}</option>
                                                ))}
                                            </select>
                                        ) : (
                                            <span>{m.role?.name ?? "—"}{m.isOwner && " 👑"}</span>
                                        )}
                                    </td>
                                    <td className="py-2 pr-2">
                                        <Badge variant={m.status === "hoatDong" ? "default" : "destructive"}>
                                            {STATUS_LABEL[m.status] ?? m.status}
                                        </Badge>
                                    </td>
                                    <td className="py-2 space-x-2">
                                        {canDeactivate && !m.isOwner && !m.isSelf && (
                                            m.status === "hoatDong" ? (
                                                <Button size="sm" variant="outline"
                                                    onClick={() => run(async () => { await workspaceApi.deactivate(m.id); await load(); }, "Đã khóa thành viên")}>
                                                    Khóa
                                                </Button>
                                            ) : (
                                                <Button size="sm" variant="outline"
                                                    onClick={() => run(async () => { await workspaceApi.activate(m.id); await load(); }, "Đã mở khóa")}>
                                                    Mở khóa
                                                </Button>
                                            )
                                        )}
                                        {isOwner && !m.isSelf && m.status === "hoatDong" && (
                                            <Button size="sm" variant="ghost" onClick={() => setTransferTo(m.id)}>
                                                Chuyển quyền sở hữu
                                            </Button>
                                        )}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>

                {isOwner && transferTo !== null && (
                    <form
                        className="border rounded p-3 space-y-2 bg-amber-50"
                        onSubmit={async (e) => {
                            e.preventDefault();
                            if (transferRole === "") return;
                            const ok = await run(
                                () => workspaceApi.transferOwnership(transferTo, Number(transferRole), password),
                                "Đã chuyển quyền sở hữu",
                            );
                            setPassword("");
                            if (ok) {
                                setTransferTo(null);
                                await usePermissionStore.getState().refresh();
                                await load();
                            }
                        }}
                    >
                        <p className="text-sm font-medium">
                            Chuyển quyền sở hữu cho {members.find((m) => m.id === transferTo)?.email}. Thao tác được ghi nhật ký kiểm toán.
                        </p>
                        <Label htmlFor="prevRole">Vai trò mới của bạn sau khi chuyển</Label>
                        <select id="prevRole" className="border rounded px-2 py-1 block" required value={transferRole}
                            onChange={(e) => setTransferRole(e.target.value === "" ? "" : Number(e.target.value))}>
                            <option value="">-- Chọn vai trò --</option>
                            {assignable.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
                        </select>
                        <Label htmlFor="pw">Nhập mật khẩu để xác nhận</Label>
                        <Input id="pw" type="password" value={password} required autoComplete="current-password"
                            onChange={(e) => setPassword(e.target.value)} />
                        <div className="space-x-2">
                            <Button type="submit" variant="destructive">Xác nhận chuyển</Button>
                            <Button type="button" variant="outline" onClick={() => setTransferTo(null)}>Hủy</Button>
                        </div>
                    </form>
                )}
            </CardContent>
        </Card>
    );
}

// ============================================================================
// Vai trò
// ============================================================================

function RoleEditor({
    catalog,
    initial,
    onSaved,
    onCancel,
}: {
    catalog: PermissionDef[];
    initial?: Role;
    onSaved: () => void;
    onCancel: () => void;
}) {
    const me = usePermissionStore((s) => s.me);
    const [name, setName] = useState(initial?.name ?? "");
    const [description, setDescription] = useState(initial?.description ?? "");
    const [selected, setSelected] = useState<Set<string>>(new Set(initial?.permissions ?? []));
    const { error, run } = useAsync();

    const groups = useMemo(() => {
        const map = new Map<string, PermissionDef[]>();
        for (const p of catalog) map.set(p.group, [...(map.get(p.group) ?? []), p]);
        return [...map.entries()];
    }, [catalog]);

    // Chỉ cho chọn quyền mà chính người dùng đang có (backend cũng kiểm tra điều này).
    const grantable = (code: string) => !!me && (me.role.isOwner || me.permissions.includes(code));

    const toggle = (code: string, on: boolean) => {
        const next = new Set(selected);
        if (on) next.add(code);
        else next.delete(code);
        setSelected(next);
    };

    return (
        <form
            className="border rounded p-4 space-y-3"
            onSubmit={async (e) => {
                e.preventDefault();
                const body = { name, description, permissions: [...selected] };
                const ok = await run(() =>
                    initial ? workspaceApi.updateRole(initial.id, body) : workspaceApi.createRole(body),
                );
                if (ok) onSaved();
            }}
        >
            <div className="grid gap-3 sm:grid-cols-2">
                <div className="space-y-1">
                    <Label htmlFor="roleName">Tên vai trò</Label>
                    <Input id="roleName" value={name} maxLength={80} required onChange={(e) => setName(e.target.value)} />
                </div>
                <div className="space-y-1">
                    <Label htmlFor="roleDesc">Mô tả</Label>
                    <Input id="roleDesc" value={description} maxLength={255} onChange={(e) => setDescription(e.target.value)} />
                </div>
            </div>
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                {groups.map(([group, perms]) => (
                    <fieldset key={group} className="border rounded p-2">
                        <legend className="px-1 text-sm font-semibold">{group}</legend>
                        {perms.map((p) => (
                            <label key={p.code} className="flex items-start gap-2 py-1 text-sm">
                                <Checkbox
                                    checked={selected.has(p.code)}
                                    disabled={!grantable(p.code)}
                                    onCheckedChange={(v) => toggle(p.code, v === true)}
                                    aria-label={p.code}
                                />
                                <span>
                                    {p.description}
                                    <span className="block text-xs text-gray-500">{p.code}</span>
                                </span>
                            </label>
                        ))}
                    </fieldset>
                ))}
            </div>
            {error && <p className="text-sm text-red-600" role="alert">{error}</p>}
            <div className="space-x-2">
                <Button type="submit">Lưu</Button>
                <Button type="button" variant="outline" onClick={onCancel}>Hủy</Button>
            </div>
        </form>
    );
}

function RolesTab({ roles, reload }: { roles: Role[]; reload: () => void }) {
    const [catalog, setCatalog] = useState<PermissionDef[]>([]);
    const [editing, setEditing] = useState<Role | "new" | null>(null);
    const { error, info, run } = useAsync();
    const canCreate = useCan("workspace.roles.create");
    const canUpdate = useCan("workspace.roles.update");
    const canDelete = useCan("workspace.roles.delete");

    useEffect(() => {
        void run(async () => setCatalog(await workspaceApi.permissions()));
    }, [run]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>Vai trò</CardTitle>
                <CardDescription>
                    Vai trò chỉ gồm các quyền trong danh mục của hệ thống. Bạn chỉ cấp được quyền mà chính bạn đang có.
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-3">
                <Notice error={error} info={info} />
                {canCreate && editing === null && (
                    <Button onClick={() => setEditing("new")}>Tạo vai trò</Button>
                )}
                {editing !== null && (
                    <RoleEditor
                        catalog={catalog}
                        initial={editing === "new" ? undefined : editing}
                        onCancel={() => setEditing(null)}
                        onSaved={() => {
                            setEditing(null);
                            reload();
                        }}
                    />
                )}
                <ul className="divide-y">
                    {roles.map((r) => (
                        <li key={r.id} className="py-3 flex flex-col sm:flex-row sm:items-center gap-2">
                            <div className="flex-1">
                                <p className="font-medium">
                                    {r.name}{" "}
                                    <Badge variant="secondary">
                                        {r.kind === "owner" ? "Chủ sở hữu" : r.kind === "sample" ? "Mẫu" : "Tùy chỉnh"}
                                    </Badge>
                                </p>
                                {r.description && <p className="text-sm text-gray-600">{r.description}</p>}
                                <p className="text-xs text-gray-500">
                                    {r.memberCount} thành viên · {r.kind === "owner" ? "toàn quyền" : `${r.permissions.length} quyền`}
                                </p>
                            </div>
                            {r.editable && (
                                <div className="space-x-2">
                                    {canUpdate && (
                                        <Button size="sm" variant="outline" onClick={() => setEditing(r)}>Sửa</Button>
                                    )}
                                    {canDelete && (
                                        <Button
                                            size="sm"
                                            variant="destructive"
                                            disabled={r.memberCount > 0}
                                            title={r.memberCount > 0 ? "Vai trò đang được gán" : undefined}
                                            onClick={() => {
                                                if (!window.confirm(`Xóa vai trò "${r.name}"?`)) return;
                                                void run(async () => { await workspaceApi.deleteRole(r.id); reload(); }, "Đã xóa vai trò");
                                            }}
                                        >
                                            Xóa
                                        </Button>
                                    )}
                                </div>
                            )}
                        </li>
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
}

// ============================================================================
// Lời mời
// ============================================================================

function InvitationsTab({ roles }: { roles: Role[] }) {
    const [items, setItems] = useState<Invitation[]>([]);
    const [email, setEmail] = useState("");
    const [roleId, setRoleId] = useState<number | "">("");
    const [link, setLink] = useState<string | null>(null);
    const { error, info, run } = useAsync();
    const canInvite = useCan("workspace.members.invite");
    const assignable = roles.filter((r) => r.kind !== "owner");

    const load = useCallback(() => run(async () => setItems(await workspaceApi.invitations())), [run]);
    useEffect(() => {
        void load();
    }, [load]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>Lời mời</CardTitle>
                <CardDescription>
                    Liên kết mời dùng một lần, hết hạn sau 72 giờ. Liên kết chỉ hiển thị một lần ngay sau khi tạo.
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-3">
                <Notice error={error} info={info} />
                {canInvite && (
                    <form
                        className="flex flex-col sm:flex-row gap-2 sm:items-end"
                        onSubmit={async (e) => {
                            e.preventDefault();
                            if (roleId === "") return;
                            setLink(null);
                            await run(async () => {
                                const res = await workspaceApi.invite(email, Number(roleId));
                                setLink(res.inviteUrl);
                                setEmail("");
                                await load();
                            }, "Đã tạo lời mời");
                        }}
                    >
                        <div className="flex-1 space-y-1">
                            <Label htmlFor="inviteEmail">Email</Label>
                            <Input id="inviteEmail" type="email" required value={email} onChange={(e) => setEmail(e.target.value)} />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="inviteRole">Vai trò</Label>
                            <select id="inviteRole" className="border rounded px-2 py-2 block" required value={roleId}
                                onChange={(e) => setRoleId(e.target.value === "" ? "" : Number(e.target.value))}>
                                <option value="">-- Chọn --</option>
                                {assignable.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
                            </select>
                        </div>
                        <Button type="submit">Mời</Button>
                    </form>
                )}
                {link && (
                    <div className="rounded border bg-blue-50 p-2 text-sm break-all">
                        <p className="font-medium">Gửi liên kết này cho người được mời (chỉ hiển thị một lần):</p>
                        <code>{link}</code>
                        <Button size="sm" variant="outline" className="ml-2" onClick={() => navigator.clipboard?.writeText(link)}>
                            Sao chép
                        </Button>
                    </div>
                )}
                <ul className="divide-y text-sm">
                    {items.map((i) => (
                        <li key={i.id} className="py-2 flex items-center gap-2">
                            <span className="flex-1">{i.email} · {i.role.name}</span>
                            <Badge variant="secondary">{STATUS_LABEL[i.status] ?? i.status}</Badge>
                            {canInvite && i.status === "choXuLy" && (
                                <Button size="sm" variant="outline"
                                    onClick={() => run(async () => { await workspaceApi.revokeInvitation(i.id); await load(); }, "Đã thu hồi")}>
                                    Thu hồi
                                </Button>
                            )}
                        </li>
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
}

// ============================================================================
// Nhật ký kiểm toán
// ============================================================================

function AuditTab() {
    const [page, setPage] = useState(0);
    const [data, setData] = useState<{ content: AuditEvent[]; totalPages: number } | null>(null);
    const { error, run } = useAsync();

    useEffect(() => {
        void run(async () => setData(await workspaceApi.audit(page)));
    }, [page, run]);

    return (
        <Card>
            <CardHeader>
                <CardTitle>Nhật ký kiểm toán</CardTitle>
            </CardHeader>
            <CardContent className="space-y-3">
                <Notice error={error} info={null} />
                <ul className="divide-y text-sm">
                    {data?.content.map((a) => (
                        <li key={a.id} className="py-2">
                            <span className="font-mono">{a.action}</span> · {a.objectType} {a.objectId ?? ""} ·{" "}
                            {a.actorEmail ?? "hệ thống"} · {new Date(a.at).toLocaleString()}
                            {a.detail != null && (
                                <pre className="text-xs text-gray-600 whitespace-pre-wrap">{JSON.stringify(a.detail)}</pre>
                            )}
                        </li>
                    ))}
                </ul>
                <div className="space-x-2">
                    <Button size="sm" variant="outline" disabled={page === 0} onClick={() => setPage(page - 1)}>Trước</Button>
                    <Button size="sm" variant="outline" disabled={!data || page + 1 >= data.totalPages} onClick={() => setPage(page + 1)}>Sau</Button>
                </div>
            </CardContent>
        </Card>
    );
}

// ============================================================================

export default function WorkspaceAdmin() {
    const me = usePermissionStore((s) => s.me);
    const loaded = usePermissionStore((s) => s.loaded);
    const canRoles = useCan("workspace.roles.read");
    const canMembers = useCan("workspace.members.read");
    const canAudit = useCan("audit.read");
    const defaultTab = canMembers ? "members" : canRoles ? "roles" : canAudit ? "audit" : "members";
    const [roles, setRoles] = useState<Role[]>([]);

    const loadRoles = useCallback(() => {
        if (!canRoles) return;
        workspaceApi.roles().then(setRoles).catch(() => setRoles([]));
    }, [canRoles]);

    useEffect(() => {
        if (!loaded) void usePermissionStore.getState().refresh();
    }, [loaded]);
    useEffect(() => {
        loadRoles();
    }, [loadRoles]);

    if (!loaded) return <p className="p-6">Đang tải...</p>;
    if (!me) return <p className="p-6 text-red-600">Không tải được thông tin workspace.</p>;

    return (
        <div className="p-4 lg:p-6 space-y-4">
            <div>
                <h1 className="text-xl font-semibold">{me.workspace.name}</h1>
                <p className="text-sm text-gray-600">
                    Vai trò của bạn: <strong>{me.role.name}</strong>
                </p>
            </div>
            <Tabs key={defaultTab} defaultValue={defaultTab}>
                <TabsList>
                    <Can permission="workspace.members.read"><TabsTrigger value="members">Thành viên</TabsTrigger></Can>
                    <Can permission="workspace.roles.read"><TabsTrigger value="roles">Vai trò</TabsTrigger></Can>
                    <Can permission="workspace.members.read"><TabsTrigger value="invitations">Lời mời</TabsTrigger></Can>
                    <Can permission="audit.read"><TabsTrigger value="audit">Nhật ký</TabsTrigger></Can>
                </TabsList>
                <Can permission="workspace.members.read">
                    <TabsContent value="members"><MembersTab roles={roles} reloadRoles={loadRoles} /></TabsContent>
                    <TabsContent value="invitations"><InvitationsTab roles={roles} /></TabsContent>
                </Can>
                <Can permission="workspace.roles.read">
                    <TabsContent value="roles"><RolesTab roles={roles} reload={loadRoles} /></TabsContent>
                </Can>
                <Can permission="audit.read">
                    <TabsContent value="audit"><AuditTab /></TabsContent>
                </Can>
            </Tabs>
        </div>
    );
}
