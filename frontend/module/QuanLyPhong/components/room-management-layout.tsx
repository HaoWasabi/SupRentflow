"use client"

import { useEffect, useMemo, useState } from "react";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { useTaiKhoanStore } from "@/zustand/taikhoan-store";
import { useCan, usePermissionStore } from "@/zustand/permission-store";
import { roomApi } from "../api/api-quan-ly-phong";
import { mapRoomResponseToRoom, type Room } from "../types/room-types";
import { getAllContracts } from "@/module/QuanLyHopDongPhong/api/api-quan-ly-hop-dong";
import type { Contract } from "@/module/QuanLyHopDongPhong/types/contract";
import { RoomFormAsDialog } from "./room-form-as-dialog";
import { BulkRoomPriceRecommendationDialog } from "./bulk-room-price-recommendation-dialog";
import GridOfRoomCard from "./grid-of-room-card";
import RoomFilterPanel from "./room-filter-panel";
import FilterComponent from "@/components/filter-component";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { LoadingGrid, ErrorState } from "@/components/states";
import {
  Search, Sparkles, TrendingUp, Wallet, DoorOpen,
  Eye, MoreHorizontal, Edit, Trash2, Images,
  Sparkles as SparklesIcon,
} from "lucide-react";
import type { RoomDetailFilters } from "../types/room-types";
import {
  Dialog, DialogContent, DialogHeader, DialogTitle, DialogDescription,
} from "@/components/ui/dialog";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem,
  DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import RoomDetailsView from "./room-details-view";
import { RoomFormAsDialog as EditDialog } from "./room-form-as-dialog";
import { roomApi as roomApiDel } from "../api/api-quan-ly-phong";
import { useToast } from "@/hook/useToast";
import { Toast } from "@/components/toast";
import RoomImagesDialog from "./room-images-dialog";
import { RoomPriceRecommendationDialog } from "./room-price-recommendation-dialog";

// ── Status config ─────────────────────────────────────────────────────────────
const STATUS_CONFIG = {
  phongTrong: {
    label:   { vi: "Trong",         en: "Vacant"       },
    dot:     "bg-emerald-500",
    border:  "border-emerald-400",
    bg:      "bg-emerald-50",
    badgeBg: "bg-emerald-50 text-emerald-600",
  },
  hoatDong: {
    label:   { vi: "Da thue",       en: "Occupied"     },
    dot:     "bg-blue-500",
    border:  "border-blue-400",
    bg:      "bg-white",
    badgeBg: "bg-blue-50 text-blue-600",
  },
  baoTri: {
    label:   { vi: "Dang sua chua", en: "Maintenance"  },
    dot:     "bg-orange-500",
    border:  "border-orange-400",
    bg:      "bg-white",
    badgeBg: "bg-orange-50 text-orange-600",
  },
} as const;

// Vietnamese labels stored separately to avoid encoding issues in the garbled-save environment
const VI_LABELS: Record<string, string> = {
  phongTrong: "C\u00f2n tr\u1ed1ng",
  hoatDong:   "\u0110\u00e3 thu\u00ea",
  baoTri:     "\u0110ang s\u1eeda ch\u1eeda",
};

type StatusKey = keyof typeof STATUS_CONFIG;
const STATUS_KEYS = Object.keys(STATUS_CONFIG) as StatusKey[];

const STATUS_FILTER_MENU = [
  { vietnamItem: "Tr\u1ed1ng",         englishItem: "Vacant",      value: "phongTrong" },
  { vietnamItem: "\u0110\u00e3 thu\u00ea",       englishItem: "Occupied",    value: "hoatDong"   },
  { vietnamItem: "\u0110ang s\u1eeda ch\u1eeda", englishItem: "Maintenance", value: "baoTri"     },
];

// ── Helpers ───────────────────────────────────────────────────────────────────
function formatVND(n: number) {
  return new Intl.NumberFormat("vi-VN").format(n) + " \u0111";
}

function floorLabel(floor: number | null | undefined, vi: boolean) {
  if (floor == null) return vi ? "Kh\u00f4ng r\u00f5 t\u1ea7ng" : "Unknown floor";
  if (floor === 0)   return vi ? "T\u1ea7ng tr\u1ec7t"          : "Ground floor";
  return vi ? `L\u1ea7u ${floor}` : `Floor ${floor}`;
}

function statusLabel(key: string, vi: boolean) {
  if (vi) return VI_LABELS[key] ?? key;
  return STATUS_CONFIG[key as StatusKey]?.label?.en ?? key;
}

// ── Stat card ─────────────────────────────────────────────────────────────────
function StatCard({ icon, sub, main, accent }: {
  icon: React.ReactNode; sub: string; main: string; accent?: string;
}) {
  return (
    <div className="rounded-xl border bg-white p-4 flex items-start gap-3 shadow-sm">
      <div className="mt-0.5 shrink-0 text-gray-400">{icon}</div>
      <div className="min-w-0">
        <p className="text-xs text-gray-500 mb-0.5">{sub}</p>
        <p className="text-xl font-bold text-gray-900 leading-tight">{main}</p>
        {accent && <p className="text-xs text-gray-500 mt-0.5">{accent}</p>}
      </div>
    </div>
  );
}

// ── Map room card ─────────────────────────────────────────────────────────────
interface MapRoomCardProps {
  room:        Room;
  tenantName?: string;
  onDetail:    () => void;
  onRefresh:   () => void;
}

function MapRoomCard({ room, tenantName, onDetail, onRefresh }: MapRoomCardProps) {
  const { language } = useLanguageStore();
  const vi = language === "vi";

  const canUpdate  = useCan("rooms.update");
  const canArchive = useCan("rooms.archive");
  const canAnalyze = useCan("pricing.analyze");

  const [imagesOpen, setImagesOpen] = useState(false);
  const [priceOpen,  setPriceOpen]  = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const { toast, showError, showSuccess, removeToast } = useToast();

  const cfg = STATUS_CONFIG[room.roomStatus as StatusKey] ?? {
    dot: "bg-gray-400", border: "border-gray-300", bg: "bg-white", badgeBg: "bg-gray-100 text-gray-600",
  };
  const label = statusLabel(room.roomStatus, vi);

  const handleDelete = async () => {
    setIsDeleting(true);
    const res = await roomApiDel.deleteRoom(room.room_id);
    setIsDeleting(false);
    if ("error" in res) {
      showError(res.error);
    } else {
      showSuccess(vi ? "\u0110\u00e3 x\u00f3a ph\u00f2ng" : "Room deleted");
      setDeleteOpen(false);
      onRefresh();
    }
  };

  return (
    <>
      {/* ── Card shell ── */}
      <div className={`rounded-2xl border-2 ${cfg.border} ${cfg.bg} flex flex-col`}>

        {/* Body */}
        <div className="p-3 flex flex-col gap-1.5 flex-1">
          {/* Row 1: room name + status badge */}
          <div className="flex items-start justify-between gap-2">
            <p className="font-bold text-sm text-gray-900 leading-snug truncate">{room.name}</p>
            <span className={`shrink-0 inline-flex items-center gap-1 text-[11px] font-medium px-2 py-0.5 rounded-full whitespace-nowrap ${cfg.badgeBg}`}>
              <span className={`h-1.5 w-1.5 rounded-full ${cfg.dot}`} />
              {label}
            </span>
          </div>

          {/* Row 2: price */}
          <p className="text-xs text-gray-500">{formatVND(room.baseRent)}</p>

          {/* Row 3: tenant name (occupied) */}
          {tenantName && (
            <p className="text-xs text-gray-700 truncate">{tenantName}</p>
          )}
        </div>

        {/* Footer: action buttons */}
        <div className="border-t border-gray-100 flex">
          <button
            type="button"
            onClick={onDetail}
            className="flex-1 flex items-center justify-center gap-1.5 py-2 text-xs text-gray-600 hover:bg-gray-50 transition-colors"
          >
            <Eye className="h-3.5 w-3.5" />
            {vi ? "Chi ti\u1ebft" : "Details"}
          </button>

          <div className="w-px bg-gray-100" />

          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button
                type="button"
                className="px-3 py-2 text-gray-500 hover:bg-gray-50 transition-colors"
                aria-label={vi ? "Th\u00eam thao t\u00e1c" : "More actions"}
              >
                <MoreHorizontal className="h-4 w-4" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-44">
              <DropdownMenuLabel>{vi ? "Thao t\u00e1c" : "Actions"}</DropdownMenuLabel>
              <DropdownMenuSeparator />

              {canUpdate && (
                <EditDialog room={room} onUpdate={onRefresh}>
                  <DropdownMenuItem onSelect={(e) => e.preventDefault()}>
                    <Edit className="h-4 w-4 mr-2" />
                    {vi ? "Ch\u1ec9nh s\u1eeda" : "Edit"}
                  </DropdownMenuItem>
                </EditDialog>
              )}

              <DropdownMenuItem onSelect={(e) => { e.preventDefault(); setImagesOpen(true); }}>
                <Images className="h-4 w-4 mr-2" />
                {vi ? "H\u00ecnh \u1ea3nh" : "Images"}
              </DropdownMenuItem>

              {canAnalyze && (
                <DropdownMenuItem onSelect={(e) => { e.preventDefault(); setPriceOpen(true); }}>
                  <SparklesIcon className="h-4 w-4 mr-2 text-indigo-500" />
                  {vi ? "AI \u0111\u1ec1 xu\u1ea5t gi\u00e1" : "Price suggestion"}
                </DropdownMenuItem>
              )}

              {canArchive && (
                <>
                  <DropdownMenuSeparator />
                  <DropdownMenuItem
                    className="text-red-600 focus:text-red-600 focus:bg-red-50"
                    onClick={() => setDeleteOpen(true)}
                  >
                    <Trash2 className="h-4 w-4 mr-2" />
                    {vi ? "X\u00f3a ph\u00f2ng" : "Delete"}
                  </DropdownMenuItem>
                </>
              )}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>

      <RoomImagesDialog
        roomId={room.room_id}
        roomName={room.name}
        open={imagesOpen}
        onOpenChange={setImagesOpen}
        onError={showError}
        onSuccess={showSuccess}
        onChanged={onRefresh}
      />

      <RoomPriceRecommendationDialog room={room} open={priceOpen} onOpenChange={setPriceOpen} onApplied={onRefresh} />

      <Dialog open={deleteOpen} onOpenChange={setDeleteOpen}>
        <DialogContent className="max-w-sm">
          <DialogHeader>
            <DialogTitle>{vi ? "X\u00f3a ph\u00f2ng" : "Delete room"}</DialogTitle>
            <DialogDescription>
              {vi
                ? `B\u1ea1n c\u00f3 ch\u1eafc mu\u1ed1n x\u00f3a ph\u00f2ng \u201c${room.name}\u201d? Thao t\u00e1c n\u00e0y kh\u00f4ng th\u1ec3 ho\u00e0n t\u00e1c.`
                : `Are you sure you want to delete "${room.name}"? This cannot be undone.`}
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="outline" onClick={() => setDeleteOpen(false)} disabled={isDeleting}>
              {vi ? "H\u1ee7y" : "Cancel"}
            </Button>
            <Button variant="destructive" onClick={handleDelete} disabled={isDeleting}>
              {isDeleting ? (vi ? "\u0110ang x\u00f3a..." : "Deleting...") : (vi ? "X\u00f3a" : "Delete")}
            </Button>
          </div>
        </DialogContent>
      </Dialog>

      {toast && <Toast key={toast.id} message={toast.message} type={toast.type} duration={toast.duration} onClose={removeToast} />}
    </>
  );
}

// ── Detail dialog ─────────────────────────────────────────────────────────────
function RoomDetailDialog({ room, contract, onClose, onRefresh }: {
  room: Room; contract: Contract | undefined; onClose: () => void; onRefresh: () => void;
}) {
  const { language } = useLanguageStore();
  const vi = language === "vi";
  const canUpdate = useCan("rooms.update");

  return (
    <Dialog open onOpenChange={(open) => { if (!open) onClose(); }}>
      <DialogContent className="max-w-2xl max-h-[85vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{room.name}</DialogTitle>
          <DialogDescription>
            {new Intl.NumberFormat("vi-VN").format(room.baseRent)} VND/th\u00e1ng
            {contract?.tenKhachThue && ` \u00b7 ${contract.tenKhachThue}`}
          </DialogDescription>
        </DialogHeader>
        <RoomDetailsView room={room} />
        {canUpdate && (
          <div className="pt-2 border-t">
            <EditDialog room={room} onUpdate={() => { onRefresh(); onClose(); }}>
              <Button variant="outline" size="sm">
                <Edit className="h-4 w-4 mr-2" />
                {vi ? "Ch\u1ec9nh s\u1eeda ph\u00f2ng" : "Edit room"}
              </Button>
            </EditDialog>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}

// ── Main layout ───────────────────────────────────────────────────────────────
export default function RoomManagementLayout() {
  const { language }    = useLanguageStore();
  const vi              = language === "vi";
  const { taiKhoan }    = useTaiKhoanStore();
  const me              = usePermissionStore((s) => s.me);
  const workspaceName   = me?.workspace?.name ?? taiKhoan?.hoTen ?? "";
  const managerId       = taiKhoan?.maTaiKhoan;
  const canCreateRoom   = useCan("rooms.create");
  const canAnalyzePrice = useCan("pricing.analyze");

  const [allRooms,   setAllRooms]   = useState<Room[]>([]);
  const [allLoading, setAllLoading] = useState(true);
  const [allError,   setAllError]   = useState<string | null>(null);
  const [contracts,  setContracts]  = useState<Contract[]>([]);
  const [activeTab,  setActiveTab]  = useState<"so-do" | "co-so">("so-do");
  const [statusFilter,  setStatusFilter]  = useState("");
  const [searchTerm,    setSearchTerm]    = useState("");
  const [detailFilters, setDetailFilters] = useState<RoomDetailFilters>({});
  const [priceAnalysisOpen, setPriceAnalysisOpen] = useState(false);
  const [detailRoom, setDetailRoom] = useState<Room | null>(null);

  const fetchAll = () => {
    if (!managerId) return;
    setAllLoading(true);
    setAllError(null);
    roomApi.getAllRoomsActive(managerId)
      .then((res) => setAllRooms(res.data.map(mapRoomResponseToRoom)))
      .catch((err) => setAllError(err instanceof Error ? err.message : "Error"))
      .finally(() => setAllLoading(false));
  };

  useEffect(() => { fetchAll(); }, [managerId]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    getAllContracts()
      .then((res) => { if (res.status === "success" && res.data) setContracts(res.data); })
      .catch(() => {});
  }, []);

  const contractByRoom = useMemo(() => {
    const map = new Map<number, Contract>();
    contracts.forEach((c) => {
      const id = typeof c.maPhong === "string" ? parseInt(c.maPhong) : (c.maPhong as number);
      if (id) map.set(id, c);
    });
    return map;
  }, [contracts]);

  const stats = useMemo(() => {
    const total    = allRooms.length;
    const occupied = allRooms.filter((r) => r.roomStatus === "hoatDong").length;
    const vacant   = allRooms.filter((r) => r.roomStatus === "phongTrong").length;
    const occupancyRate = total > 0 ? Math.round((occupied / total) * 100) : 0;
    const monthlyRent = Array.from(contractByRoom.values()).reduce((s, c) => {
      const v = c.tienPhong != null ? parseFloat(String(c.tienPhong)) : 0;
      return s + (isNaN(v) ? 0 : v);
    }, 0);
    const lostRevenue = allRooms
      .filter((r) => r.roomStatus === "phongTrong")
      .reduce((s, r) => s + (r.baseRent || 0), 0);
    return { total, occupied, vacant, occupancyRate, monthlyRent, lostRevenue };
  }, [allRooms, contractByRoom]);

  const countsByStatus = useMemo(() => {
    const m: Record<string, number> = { "": allRooms.length };
    STATUS_KEYS.forEach((k) => { m[k] = allRooms.filter((r) => r.roomStatus === k).length; });
    return m;
  }, [allRooms]);

  const floors = useMemo(() => {
    const filtered = statusFilter ? allRooms.filter((r) => r.roomStatus === statusFilter) : allRooms;
    const map = new Map<number, Room[]>();
    filtered.forEach((r) => {
      const f = r.details.viTriTang ?? 0;
      if (!map.has(f)) map.set(f, []);
      map.get(f)!.push(r);
    });
    return Array.from(map.entries()).sort(([a], [b]) => a - b);
  }, [allRooms, statusFilter]);

  function StatusChip({ value, label: chipLabel }: { value: string; label: string }) {
    const count  = countsByStatus[value] ?? 0;
    const active = statusFilter === value;
    return (
      <button
        type="button"
        onClick={() => setStatusFilter(active ? "" : value)}
        className={`inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-sm font-medium border transition-colors
          ${active
            ? "bg-blue-600 text-white border-blue-600"
            : "bg-white text-gray-700 border-gray-200 hover:border-blue-400 hover:text-blue-600"
          }`}
      >
        {chipLabel}
        <span className={`text-xs rounded-full px-1.5 ${active ? "bg-white/25" : "bg-gray-100"}`}>{count}</span>
      </button>
    );
  }

  if (allLoading) return <div className="pt-8 pb-8 px-4 lg:px-6"><LoadingGrid /></div>;
  if (allError)   return <div className="pt-8 pb-8 px-4 lg:px-6"><ErrorState message={allError} onRetry={fetchAll} /></div>;

  return (
    <div className="pt-8 pb-8 px-4 lg:px-6 min-w-0 flex flex-col gap-5">

      {/* Header */}
      <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
        <div>
          <h1 className="text-2xl font-bold text-gray-900">{vi ? "Ph\u00f2ng" : "Rooms"}</h1>
          <p className="text-sm text-gray-500 mt-0.5">
            {workspaceName && <span>{workspaceName} \u00b7 </span>}
            {stats.total} {vi ? "ph\u00f2ng" : "rooms"} \u00b7 {stats.occupied} {vi ? "\u0111ang thu\u00ea" : "occupied"} \u00b7 {stats.vacant} {vi ? "tr\u1ed1ng" : "vacant"}
          </p>
        </div>
        <div className="flex flex-wrap gap-2 shrink-0">
          {canAnalyzePrice && (
            <Button type="button" variant="outline" onClick={() => setPriceAnalysisOpen(true)}>
              <Sparkles className="h-4 w-4 text-indigo-600" />
              {vi ? "AI ph\u00e2n t\u00edch gi\u00e1" : "Analyze prices"}
            </Button>
          )}
          {canCreateRoom && <RoomFormAsDialog />}
        </div>
      </div>

      {canAnalyzePrice && (
        <BulkRoomPriceRecommendationDialog open={priceAnalysisOpen} onOpenChange={setPriceAnalysisOpen} />
      )}

      {/* Tabs */}
      <div className="flex border-b border-gray-200">
        {(["so-do", "co-so"] as const).map((tab) => (
          <button
            key={tab}
            type="button"
            onClick={() => setActiveTab(tab)}
            className={`px-4 py-2 text-sm font-medium border-b-2 transition-colors -mb-px
              ${activeTab === tab
                ? "border-blue-600 text-blue-600"
                : "border-transparent text-gray-500 hover:text-gray-700"}`}
          >
            {tab === "so-do"
              ? (vi ? "S\u01a1 \u0111\u1ed3 ph\u00f2ng" : "Room map")
              : (vi ? "C\u01a1 s\u1edf" : "List")}
          </button>
        ))}
      </div>

      {/* Status filter chips */}
      <div className="flex flex-wrap gap-2">
        <StatusChip value="" label={vi ? "T\u1ea5t c\u1ea3" : "All"} />
        {STATUS_KEYS.map((k) => (
          <StatusChip key={k} value={k} label={statusLabel(k, vi)} />
        ))}
      </div>

      {/* Stat cards */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
        <StatCard
          icon={<TrendingUp className="h-5 w-5" />}
          sub={vi ? "T\u1ec9 l\u1ec7 l\u1ea5p \u0111\u1ea7y" : "Occupancy rate"}
          main={`${stats.occupancyRate}%`}
          accent={vi ? `${stats.occupied}/${stats.total} ph\u00f2ng` : `${stats.occupied}/${stats.total} rooms`}
        />
        <StatCard
          icon={<Wallet className="h-5 w-5" />}
          sub={vi ? "Ti\u1ec1n thu\u00ea/th\u00e1ng theo h\u1ee3p \u0111\u1ed3ng" : "Monthly rent under contracts"}
          main={new Intl.NumberFormat("vi-VN").format(stats.monthlyRent) + " \u0111"}
        />
        <StatCard
          icon={<DoorOpen className="h-5 w-5" />}
          sub={vi ? "Ph\u00f2ng tr\u1ed1ng \u00b7 Doanh thu b\u1ecf l\u1ee1" : "Vacant \u00b7 Lost revenue"}
          main={new Intl.NumberFormat("vi-VN").format(stats.lostRevenue) + " \u0111"}
          accent={vi ? `${stats.vacant} ph\u00f2ng tr\u1ed1ng` : `${stats.vacant} vacant rooms`}
        />
      </div>

      {/* Color legend */}
      <div className="flex flex-wrap gap-4">
        {STATUS_KEYS.map((k) => (
          <div key={k} className="flex items-center gap-1.5 text-xs text-gray-600">
            <span className={`inline-block h-2.5 w-2.5 rounded-full ${STATUS_CONFIG[k].dot}`} />
            {statusLabel(k, vi)}
          </div>
        ))}
      </div>

      {/* Tab content */}
      {activeTab === "so-do" ? (

        <div className="flex flex-col gap-8">
          {floors.length === 0 ? (
            <p className="text-sm text-gray-500 text-center py-10">
              {vi ? "Kh\u00f4ng c\u00f3 ph\u00f2ng n\u00e0o." : "No rooms found."}
            </p>
          ) : floors.map(([floor, rooms]) => (
            <div key={floor}>
              <h3 className="text-sm font-semibold text-gray-600 mb-3">{floorLabel(floor, vi)}</h3>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-3">
                {rooms.map((room) => {
                  const contract   = contractByRoom.get(room.room_id);
                  const tenantName = contract?.tenKhachThue ?? undefined;
                  return (
                    <MapRoomCard
                      key={room.room_id}
                      room={room}
                      tenantName={tenantName}
                      onDetail={() => setDetailRoom(room)}
                      onRefresh={fetchAll}
                    />
                  );
                })}
              </div>
            </div>
          ))}
        </div>

      ) : (

        <div className="flex flex-col gap-4">
          <div className="flex flex-col sm:flex-row gap-3">
            <div className="relative flex-1">
              <Search className="absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-gray-400" />
              <Input
                placeholder={vi ? "T\u00ecm theo m\u00e3 ph\u00f2ng, t\u00ean ho\u1eb7c \u0111\u1ecba ch\u1ec9..." : "Search by ID, name or address..."}
                className="pl-10"
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
              />
            </div>
            <FilterComponent menu={STATUS_FILTER_MENU} onFilterChange={setStatusFilter} selectedFilter={statusFilter} />
          </div>
          <RoomFilterPanel value={detailFilters} onChange={setDetailFilters} />
          <GridOfRoomCard searchTerm={searchTerm} statusFilter={statusFilter} detailFilters={detailFilters} />
        </div>

      )}

      {detailRoom && (
        <RoomDetailDialog
          room={detailRoom}
          contract={contractByRoom.get(detailRoom.room_id)}
          onClose={() => setDetailRoom(null)}
          onRefresh={() => { fetchAll(); setDetailRoom(null); }}
        />
      )}

    </div>
  );
}
