"use client"

import { useEffect, useRef, useState } from "react";
import { Input } from "@/components/ui/input";
import { useToast } from "@/hook/useToast";
import { getDichVuApi } from "@/module/QuanLyDichVuPhong/api/api-quan-ly-dich-vu-phong";
import type { ContractService, ContractServiceRequest, DichVuResponse } from "@/module/QuanLyDichVuPhong/types/dich-vu-types";
import { contractServiceRequest, getContractServices } from "../api/api-contract-services";
import { useLanguageStore } from "@/zustand/language-tranlator";

interface Props {
    contractId?: number;
    onChange: (services: ContractServiceRequest[], initial?: boolean) => void;
}

export default function ContractServiceSelector({ contractId, onChange }: Props) {
    const { language } = useLanguageStore();
    const { showError } = useToast();
    const onChangeRef = useRef(onChange);
    onChangeRef.current = onChange;
    const [catalog, setCatalog] = useState<DichVuResponse[]>([]);
    const [selected, setSelected] = useState<ContractServiceRequest[]>([]);
    const [inactiveLinkedIds, setInactiveLinkedIds] = useState<Set<number>>(new Set());
    const [loading, setLoading] = useState(true);
    const vi = language === "vi";

    useEffect(() => {
        let active = true;
        const load = async () => {
            setLoading(true);
            try {
                const [catalogResult, linkedServices] = await Promise.all([
                    getDichVuApi(),
                    contractId ? getContractServices(contractId) : Promise.resolve([] as ContractService[]),
                ]);
                if (!active) return;
                const activeLinks = linkedServices.filter((service) => service.trangThai === "hoatDong");
                const linked = activeLinks.map(contractServiceRequest);
                setCatalog(catalogResult.data);
                setSelected(linked);
                setInactiveLinkedIds(new Set(activeLinks
                    .filter((service) => service.trangThaiDichVu !== "hoatDong")
                    .map((service) => service.maDichVu)));
                onChangeRef.current(linked, true);
            } catch (error) {
                if (active) showError(error instanceof Error ? error.message : (vi ? "Không thể tải dịch vụ." : "Could not load services."));
            } finally {
                if (active) setLoading(false);
            }
        };
        void load();
        return () => { active = false; };
    }, [contractId, showError, vi]);

    const update = (next: ContractServiceRequest[]) => {
        setSelected(next);
        onChangeRef.current(next);
    };

    const toggle = (service: DichVuResponse, checked: boolean) => {
        if (checked) {
            update([...selected, {
                maDichVu: service.maDichVu,
                donGiaThoaThuan: Number(service.donGia),
                ...(service.kieuTinh === "SO_LUONG" ? { soLuongMacDinh: 1 } : {}),
            }]);
        } else {
            update(selected.filter((item) => item.maDichVu !== service.maDichVu));
        }
    };

    const updateField = (serviceId: number, field: "donGiaThoaThuan" | "soLuongMacDinh", value: string) => {
        update(selected.map((item) => item.maDichVu === serviceId
            ? { ...item, [field]: value === "" ? undefined : Number(value) }
            : item));
    };

    if (loading) {
        return <p className="text-sm text-muted-foreground">{vi ? "Đang tải dịch vụ..." : "Loading services..."}</p>;
    }

    if (!catalog.length) {
        return <p className="text-sm text-muted-foreground">{vi ? "Hãy tạo dịch vụ trong danh mục trước." : "Create services in the catalog first."}</p>;
    }

    return (
        <div className="space-y-3">
            {catalog.map((service) => {
                const selection = selected.find((item) => item.maDichVu === service.maDichVu);
                const locked = inactiveLinkedIds.has(service.maDichVu);
                const kind = service.kieuTinh === "CO_DINH"
                    ? (vi ? "Cố định" : "Fixed")
                    : service.kieuTinh === "SO_LUONG" ? (vi ? "Theo số lượng" : "Quantity") : (vi ? "Theo chỉ số" : "Meter");
                return (
                    <div key={service.maDichVu} className="grid gap-3 rounded-lg border p-3 md:grid-cols-[minmax(0,1fr)_150px_150px] md:items-center">
                        <label className="flex items-start gap-3">
                            <input
                                type="checkbox"
                                checked={!!selection}
                                disabled={locked || service.trangThai !== "hoatDong"}
                                onChange={(event) => toggle(service, event.target.checked)}
                                className="mt-1 h-4 w-4"
                            />
                            <span>
                                <span className="block font-medium">{service.tenDichVu}</span>
                                <span className="text-xs text-muted-foreground">
                                    {kind} · {service.donViTinh}
                                    {service.trangThai !== "hoatDong" ? ` · ${vi ? "Đã ngừng" : "Inactive"}` : ""}
                                </span>
                            </span>
                        </label>
                        {selection ? (
                            <>
                                <div className="space-y-1">
                                    <label className="text-xs text-muted-foreground">{vi ? "Đơn giá thỏa thuận" : "Agreed rate"}</label>
                                    <Input
                                        type="number"
                                        min="0"
                                        step="0.01"
                                        required
                                        value={selection.donGiaThoaThuan ?? ""}
                                        onChange={(event) => updateField(service.maDichVu, "donGiaThoaThuan", event.target.value)}
                                        aria-label={`${service.tenDichVu} ${vi ? "đơn giá" : "rate"}`}
                                    />
                                </div>
                                {service.kieuTinh === "SO_LUONG" ? (
                                    <div className="space-y-1">
                                        <label className="text-xs text-muted-foreground">{vi ? "Số lượng mặc định" : "Default quantity"}</label>
                                        <Input
                                            type="number"
                                            min="0"
                                            step="0.01"
                                            required
                                            value={selection.soLuongMacDinh ?? ""}
                                            onChange={(event) => updateField(service.maDichVu, "soLuongMacDinh", event.target.value)}
                                            aria-label={`${service.tenDichVu} ${vi ? "số lượng mặc định" : "default quantity"}`}
                                        />
                                    </div>
                                ) : <span />}
                            </>
                        ) : <span className="md:col-span-2 text-xs text-muted-foreground">{Number(service.donGia).toLocaleString("vi-VN")} ₫ / {service.donViTinh}</span>}
                    </div>
                );
            })}
        </div>
    );
}
