"use client"

import { useCallback, useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useConfirm } from "@/components/confirm-dialog";
import { useToast } from "@/hook/useToast";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { useCan } from "@/zustand/permission-store";
import { Trash2 } from "lucide-react";
import { createDichVuApi, deleteDichVuApi, getDichVuApi, setDichVuStatusApi, updateDichVuApi } from "../api/api-quan-ly-dich-vu-phong";
import type { DichVuRequest, DichVuResponse, ServiceBillingKind } from "../types/dich-vu-types";

// Đơn vị mặc định khi chọn kiểu tính "Cố định hàng tháng".
const MONTHLY_UNIT = "tháng";

const emptyForm: DichVuRequest = {
    tenDichVu: "",
    donViTinh: MONTHLY_UNIT,
    donGia: 0,
    kieuTinh: "CO_DINH",
};

export default function ServiceCatalog() {
    const { language } = useLanguageStore();
    const { showError, showSuccess } = useToast();
    const { confirm: askConfirm, ConfirmDialog } = useConfirm();
    const [services, setServices] = useState<DichVuResponse[]>([]);
    const [loading, setLoading] = useState(true);
    const [saving, setSaving] = useState(false);
    const [dialogOpen, setDialogOpen] = useState(false);
    const [editing, setEditing] = useState<DichVuResponse | null>(null);
    const [form, setForm] = useState<DichVuRequest>(emptyForm);
    const [query, setQuery] = useState("");
    const [statusFilter, setStatusFilter] = useState<"all" | "hoatDong" | "daNgung">("all");
    const [deletingId, setDeletingId] = useState<number | null>(null);
    const vi = language === "vi";
    const canManage = useCan("services.manage");

    const loadServices = useCallback(async () => {
        setLoading(true);
        try {
            const result = await getDichVuApi();
            setServices(result.data);
        } catch (error) {
            showError(error instanceof Error ? error.message : (vi ? "Không thể tải dịch vụ" : "Failed to load services"));
        } finally {
            setLoading(false);
        }
    }, [showError, vi]);

    useEffect(() => {
        void loadServices();
    }, [loadServices]);

    const visibleServices = useMemo(() => {
        const normalizedQuery = query.trim().toLocaleLowerCase();
        return services.filter((service) =>
            (statusFilter === "all" || service.trangThai === statusFilter)
            && (!normalizedQuery
                || service.tenDichVu.toLocaleLowerCase().includes(normalizedQuery)
                || service.donViTinh.toLocaleLowerCase().includes(normalizedQuery)),
        );
    }, [query, services, statusFilter]);

    const openCreate = () => {
        setEditing(null);
        setForm(emptyForm);
        setDialogOpen(true);
    };

    const openEdit = (service: DichVuResponse) => {
        setEditing(service);
        setForm({
            tenDichVu: service.tenDichVu,
            donViTinh: service.donViTinh,
            donGia: service.donGia,
            kieuTinh: service.kieuTinh,
            trangThai: service.trangThai,
        });
        setDialogOpen(true);
    };

    const submit = async (event: React.FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        if (!form.tenDichVu.trim() || !form.donViTinh.trim() || !Number.isFinite(form.donGia) || form.donGia < 0) {
            showError(vi ? "Vui lòng nhập tên, đơn vị và đơn giá hợp lệ." : "Enter a name, unit, and valid non-negative price.");
            return;
        }
        setSaving(true);
        try {
            if (editing) {
                await updateDichVuApi(editing.maDichVu, form);
            } else {
                await createDichVuApi(form);
            }
            setDialogOpen(false);
            showSuccess(vi ? "Đã lưu dịch vụ." : "Service saved.");
            await loadServices();
        } catch (error) {
            showError(error instanceof Error ? error.message : (vi ? "Không thể lưu dịch vụ." : "Could not save service."));
        } finally {
            setSaving(false);
        }
    };

    const toggleStatus = async (service: DichVuResponse) => {
        try {
            await setDichVuStatusApi(service.maDichVu, service.trangThai !== "hoatDong");
            showSuccess(vi ? "Đã cập nhật trạng thái dịch vụ." : "Service status updated.");
            await loadServices();
        } catch (error) {
            showError(error instanceof Error ? error.message : (vi ? "Không thể cập nhật trạng thái." : "Could not update status."));
        }
    };

    const deleteService = async (service: DichVuResponse) => {
        const confirmed = await askConfirm({
            title: vi ? "Xóa dịch vụ vĩnh viễn?" : "Permanently delete service?",
            message: vi
                ? `Bạn có chắc muốn xóa dịch vụ "${service.tenDichVu}"? Dịch vụ đã dùng trong hợp đồng hoặc có dữ liệu sử dụng sẽ không thể xóa.`
                : `Are you sure you want to delete "${service.tenDichVu}"? Services linked to contracts or usage records cannot be deleted.`,
            confirmText: vi ? "Xóa vĩnh viễn" : "Delete permanently",
            destructive: true,
        });
        if (!confirmed) return;

        setDeletingId(service.maDichVu);
        try {
            await deleteDichVuApi(service.maDichVu);
            showSuccess(vi ? "Đã xóa dịch vụ." : "Service deleted.");
            await loadServices();
        } catch (error) {
            showError(error instanceof Error ? error.message : (vi ? "Không thể xóa dịch vụ." : "Could not delete service."));
        } finally {
            setDeletingId(null);
        }
    };

    const kindLabel = (kind: ServiceBillingKind) => ({
        CO_DINH: vi ? "Cố định hàng tháng" : "Fixed monthly",
        SO_LUONG: vi ? "Theo số lượng" : "By quantity",
        CHI_SO: vi ? "Theo chỉ số" : "By meter reading",
    })[kind];

    return (
        <>
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                    <CardTitle>{vi ? "Danh mục dịch vụ" : "Service catalog"}</CardTitle>
                    {canManage && <Button onClick={openCreate}>{vi ? "Thêm dịch vụ" : "Add service"}</Button>}
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex flex-col gap-3 sm:flex-row">
                        <Input
                            value={query}
                            onChange={(event) => setQuery(event.target.value)}
                            placeholder={vi ? "Tìm tên dịch vụ hoặc đơn vị..." : "Search service or unit..."}
                            aria-label={vi ? "Tìm dịch vụ" : "Search services"}
                        />
                        <select
                            className="h-10 rounded-md border bg-background px-3 text-sm"
                            value={statusFilter}
                            onChange={(event) => setStatusFilter(event.target.value as typeof statusFilter)}
                            aria-label={vi ? "Lọc trạng thái dịch vụ" : "Filter service status"}
                        >
                            <option value="all">{vi ? "Tất cả trạng thái" : "All statuses"}</option>
                            <option value="hoatDong">{vi ? "Đang hoạt động" : "Active"}</option>
                            <option value="daNgung">{vi ? "Đã ngừng" : "Inactive"}</option>
                        </select>
                    </div>
                    {loading ? (
                        <p className="py-8 text-center text-muted-foreground">{vi ? "Đang tải..." : "Loading..."}</p>
                    ) : visibleServices.length === 0 ? (
                        <p className="py-8 text-center text-muted-foreground">{vi ? "Không có dịch vụ phù hợp." : "No matching services."}</p>
                    ) : (
                        <div className="overflow-x-auto">
                            <table className="w-full min-w-[680px] text-sm">
                                <thead>
                                    <tr className="border-b text-left">
                                        <th className="p-3">{vi ? "Tên dịch vụ" : "Service"}</th>
                                        <th className="p-3">{vi ? "Cách tính" : "Billing"}</th>
                                        <th className="p-3">{vi ? "Đơn vị" : "Unit"}</th>
                                        <th className="p-3 text-right">{vi ? "Đơn giá" : "Rate"}</th>
                                        <th className="p-3">{vi ? "Trạng thái" : "Status"}</th>
                                        {canManage && <th className="p-3 text-right">{vi ? "Thao tác" : "Actions"}</th>}
                                    </tr>
                                </thead>
                                <tbody>
                                    {visibleServices.map((service) => (
                                        <tr key={service.maDichVu} className="border-b last:border-0">
                                            <td className="p-3 font-medium">{service.tenDichVu}</td>
                                            <td className="p-3">{kindLabel(service.kieuTinh)}</td>
                                            <td className="p-3">{service.donViTinh}</td>
                                            <td className="p-3 text-right">{Number(service.donGia).toLocaleString("vi-VN")} ₫</td>
                                            <td className="p-3">{service.trangThai === "hoatDong" ? (vi ? "Đang hoạt động" : "Active") : (vi ? "Đã ngừng" : "Inactive")}</td>
                                            {canManage && <td className="space-x-2 p-3 text-right">
                                                <Button variant="outline" size="sm" onClick={() => openEdit(service)}>{vi ? "Sửa" : "Edit"}</Button>
                                                <Button variant="outline" size="sm" onClick={() => void toggleStatus(service)}>
                                                    {service.trangThai === "hoatDong" ? (vi ? "Ngừng" : "Deactivate") : (vi ? "Kích hoạt" : "Activate")}
                                                </Button>
                                                <Button
                                                    variant="destructive"
                                                    size="sm"
                                                    disabled={deletingId !== null}
                                                    onClick={() => void deleteService(service)}
                                                    aria-label={vi ? `Xóa dịch vụ ${service.tenDichVu}` : `Delete ${service.tenDichVu}`}
                                                >
                                                    <Trash2 className="mr-1 h-4 w-4" />
                                                    {deletingId === service.maDichVu
                                                        ? (vi ? "Đang xóa..." : "Deleting...")
                                                        : (vi ? "Xóa" : "Delete")}
                                                </Button>
                                            </td>}
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    )}
                </CardContent>
            </Card>

            <ConfirmDialog />

            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>{editing ? (vi ? "Chỉnh sửa dịch vụ" : "Edit service") : (vi ? "Thêm dịch vụ" : "Add service")}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submit} className="space-y-4">
                        <div className="space-y-2">
                            <Label htmlFor="service-name">{vi ? "Tên dịch vụ" : "Service name"}</Label>
                            <Input id="service-name" maxLength={120} required value={form.tenDichVu} onChange={(event) => setForm({ ...form, tenDichVu: event.target.value })} />
                        </div>
                        <div className="space-y-2">
                            <Label htmlFor="service-kind">{vi ? "Cách tính tiền" : "Billing method"}</Label>
                            <select
                                id="service-kind"
                                className="h-10 w-full rounded-md border bg-background px-3 text-sm"
                                value={form.kieuTinh}
                                onChange={(event) => {
                                    const kieuTinh = event.target.value as ServiceBillingKind;
                                    setForm((prev) => {
                                        const unit = prev.donViTinh.trim();
                                        let donViTinh = prev.donViTinh;
                                        if (kieuTinh === "CO_DINH") {
                                            donViTinh = MONTHLY_UNIT;
                                        } else if (unit === MONTHLY_UNIT) {
                                            // Bỏ đơn vị "tháng" tự điền để người dùng nhập đơn vị phù hợp (kWh, m³, người...).
                                            donViTinh = "";
                                        }
                                        return { ...prev, kieuTinh, donViTinh };
                                    });
                                }}
                            >
                                <option value="CO_DINH">{vi ? "Cố định hàng tháng" : "Fixed monthly"}</option>
                                <option value="SO_LUONG">{vi ? "Theo số lượng" : "By quantity"}</option>
                                <option value="CHI_SO">{vi ? "Theo chỉ số" : "By meter reading"}</option>
                            </select>
                        </div>
                        <div className="grid grid-cols-2 gap-4">
                            <div className="space-y-2">
                                <Label htmlFor="service-unit">{vi ? "Đơn vị tính" : "Unit"}</Label>
                                <Input id="service-unit" maxLength={40} required value={form.donViTinh} onChange={(event) => setForm({ ...form, donViTinh: event.target.value })} />
                            </div>
                            <div className="space-y-2">
                                <Label htmlFor="service-price">{vi ? "Đơn giá (₫)" : "Rate (₫)"}</Label>
                                <Input id="service-price" type="number" min="0" step="0.01" required value={form.donGia} onChange={(event) => setForm({ ...form, donGia: Number(event.target.value) })} />
                            </div>
                        </div>
                        <DialogFooter>
                            <Button type="button" variant="outline" onClick={() => setDialogOpen(false)} disabled={saving}>{vi ? "Hủy" : "Cancel"}</Button>
                            <Button type="submit" disabled={saving}>{saving ? (vi ? "Đang lưu..." : "Saving...") : (vi ? "Lưu" : "Save")}</Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </>
    );
}
