"use client";

import { useEffect, useState } from "react";
import { AlertCircle, Sparkles } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { roomApi, RoomResponse } from "../api/api-quan-ly-phong";
import {
  roomPricingApi,
  RoomPriceRecommendation,
} from "../api/room-pricing-api";

interface BulkRoomPriceRecommendationDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

const MAX_BULK_ROOMS = 50;

const formatMoney = (value: number | null) =>
  value === null ? "—" : `${new Intl.NumberFormat("vi-VN").format(value)} ₫`;

export function BulkRoomPriceRecommendationDialog({
  open,
  onOpenChange,
}: BulkRoomPriceRecommendationDialogProps) {
  const { language } = useLanguageStore();
  const [rooms, setRooms] = useState<RoomResponse[]>([]);
  const [selectedRoomIds, setSelectedRoomIds] = useState<number[]>([]);
  const [roomsLoading, setRoomsLoading] = useState(false);
  const [results, setResults] = useState<RoomPriceRecommendation[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;

    let cancelled = false;
    setRoomsLoading(true);
    setError(null);
    setRooms([]);
    setSelectedRoomIds([]);
    setResults([]);

    roomApi
      .getAllRoomsActive()
      .then(({ data }) => {
        if (!cancelled) setRooms(data);
      })
      .catch((requestError: unknown) => {
        if (!cancelled) {
          setError(
            requestError instanceof Error
              ? requestError.message
              : language === "vi"
                ? "Không thể tải danh sách phòng."
                : "Unable to load rooms.",
          );
        }
      })
      .finally(() => {
        if (!cancelled) setRoomsLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [open, language]);

  const handleRoomToggle = (roomId: number, checked: boolean) => {
    setError(null);
    if (!checked) {
      setSelectedRoomIds((current) => current.filter((id) => id !== roomId));
      return;
    }

    if (selectedRoomIds.length >= MAX_BULK_ROOMS) {
      setError(
        language === "vi"
          ? `Chỉ có thể chọn tối đa ${MAX_BULK_ROOMS} phòng mỗi lần.`
          : `You can select at most ${MAX_BULK_ROOMS} rooms at a time.`,
      );
      return;
    }

    setSelectedRoomIds((current) =>
      current.includes(roomId) ? current : [...current, roomId],
    );
  };

  const handleSelectAll = () => {
    const roomIds = rooms
      .slice(0, MAX_BULK_ROOMS)
      .map((room) => room.maPhong);
    setSelectedRoomIds(roomIds);
    setError(
      rooms.length > MAX_BULK_ROOMS
        ? language === "vi"
          ? `Đã chọn ${MAX_BULK_ROOMS} phòng đầu tiên; mỗi lần phân tích tối đa ${MAX_BULK_ROOMS} phòng.`
          : `Selected the first ${MAX_BULK_ROOMS} rooms; the limit is ${MAX_BULK_ROOMS} per analysis.`
        : null,
    );
  };

  const analyzeRooms = async () => {
    if (selectedRoomIds.length === 0) {
      setError(
        language === "vi"
          ? "Vui lòng chọn ít nhất một phòng."
          : "Select at least one room.",
      );
      return;
    }

    setLoading(true);
    setError(null);
    setResults([]);
    try {
      setResults(await roomPricingApi.analyzeMany(selectedRoomIds));
    } catch (requestError) {
      setError(
        requestError instanceof Error
          ? requestError.message
          : language === "vi"
            ? "Không thể phân tích danh sách phòng."
            : "Unable to analyze the selected rooms.",
      );
    } finally {
      setLoading(false);
    }
  };

  const actionLabel = (action: RoomPriceRecommendation["recommendation"]) => {
    const labels = {
      INCREASE: language === "vi" ? "Tăng giá" : "Increase",
      HOLD: language === "vi" ? "Giữ giá" : "Hold",
      DECREASE: language === "vi" ? "Giảm giá" : "Decrease",
      INSUFFICIENT_DATA: language === "vi" ? "Thiếu dữ liệu" : "Insufficient",
    };
    return labels[action];
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(nextOpen) => {
        onOpenChange(nextOpen);
        if (!nextOpen) {
          setRooms([]);
          setSelectedRoomIds([]);
          setResults([]);
          setError(null);
        }
      }}
    >
      <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-5xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Sparkles className="h-5 w-5 text-indigo-600" />
            {language === "vi" ? "Phân tích giá nhiều phòng" : "Analyze multiple rooms"}
          </DialogTitle>
          <DialogDescription>
            {language === "vi"
              ? "Chọn một hoặc nhiều phòng cần phân tích. So sánh giá tháng trên hợp đồng; hóa đơn chưa xóa xác nhận các hợp đồng cũ."
              : "Select one or more rooms to analyze. Compares agreed monthly contract rents; non-deleted invoices confirm prior leases."}
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-4">
          {error && (
            <div
              role="alert"
              className="flex items-start gap-2 rounded-lg border border-red-200 bg-red-50 p-3 text-sm text-red-700"
            >
              <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
              <span>{error}</span>
            </div>
          )}

          <section className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-sm font-medium">
                {language === "vi"
                  ? `Đã chọn ${selectedRoomIds.length}/${MAX_BULK_ROOMS} phòng`
                  : `Selected ${selectedRoomIds.length}/${MAX_BULK_ROOMS} rooms`}
              </p>
              <div className="flex gap-2">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={handleSelectAll}
                  disabled={roomsLoading || loading || rooms.length === 0}
                >
                  {language === "vi" ? "Chọn tối đa 50" : "Select up to 50"}
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => setSelectedRoomIds([])}
                  disabled={loading || selectedRoomIds.length === 0}
                >
                  {language === "vi" ? "Bỏ chọn" : "Clear"}
                </Button>
              </div>
            </div>

            <div className="max-h-56 space-y-1 overflow-y-auto rounded-lg border p-2">
              {roomsLoading ? (
                <p className="py-4 text-center text-sm text-gray-600">
                  {language === "vi"
                    ? "Đang tải danh sách phòng..."
                    : "Loading rooms..."}
                </p>
              ) : rooms.length === 0 ? (
                <p className="py-4 text-center text-sm text-gray-600">
                  {language === "vi"
                    ? "Không có phòng để phân tích."
                    : "No rooms available to analyze."}
                </p>
              ) : (
                rooms.map((room) => {
                  const selected = selectedRoomIds.includes(room.maPhong);
                  return (
                    <label
                      key={room.maPhong}
                      className="flex cursor-pointer items-start gap-3 rounded-md p-2 hover:bg-gray-50"
                    >
                      <Checkbox
                        checked={selected}
                        onCheckedChange={(checked) =>
                          handleRoomToggle(room.maPhong, checked === true)
                        }
                        disabled={
                          loading ||
                          (!selected &&
                            selectedRoomIds.length >= MAX_BULK_ROOMS)
                        }
                        aria-label={`${room.tenPhong} (#${room.maPhong})`}
                      />
                      <span className="min-w-0">
                        <span className="block text-sm font-medium">
                          {room.tenPhong || `#${room.maPhong}`}
                        </span>
                        <span className="block truncate text-xs text-gray-500">
                          #{room.maPhong} · {room.diaChi} · {room.loaiPhong}
                        </span>
                      </span>
                    </label>
                  );
                })
              )}
            </div>
          </section>

          {loading && (
            <p className="py-8 text-center text-sm text-gray-600">
              {language === "vi" ? "Đang phân tích..." : "Analyzing..."}
            </p>
          )}

          {!loading && results.length > 0 && (
            <div className="overflow-x-auto rounded-lg border">
              <table className="w-full min-w-[760px] text-left text-sm">
                <thead className="bg-gray-50 text-gray-700">
                  <tr>
                    <th className="p-3">{language === "vi" ? "Phòng" : "Room"}</th>
                    <th className="p-3">{language === "vi" ? "Giá hiện tại" : "Current"}</th>
                    <th className="p-3">{language === "vi" ? "Giá tham chiếu" : "Reference"}</th>
                    <th className="p-3">{language === "vi" ? "Giá đề xuất" : "Suggested"}</th>
                    <th className="p-3">{language === "vi" ? "Chênh lệch" : "Difference"}</th>
                    <th className="p-3">{language === "vi" ? "Khuyến nghị" : "Recommendation"}</th>
                  </tr>
                </thead>
                <tbody>
                  {results.map((result) => (
                    <tr key={result.id} className="border-t align-top">
                      <td className="p-3">
                        <p className="font-medium">{result.roomName || `#${result.roomId}`}</p>
                        <p className="text-xs text-gray-500">
                          {result.comparableCount}/{result.minimumComparables}{" "}
                          {language === "vi" ? "phòng so sánh" : "comparables"}
                        </p>
                      </td>
                      <td className="p-3">{formatMoney(result.currentPrice)}</td>
                      <td className="p-3">{formatMoney(result.referencePrice)}</td>
                      <td className="p-3">{formatMoney(result.recommendedPrice)}</td>
                      <td className="p-3">
                        {result.differencePercent === null
                          ? "—"
                          : `${result.differencePercent > 0 ? "+" : ""}${result.differencePercent}%`}
                      </td>
                      <td className="p-3">
                        <span className="font-medium">{actionLabel(result.recommendation)}</span>
                        <details className="mt-1 text-xs text-gray-600">
                          <summary className="cursor-pointer">
                            {language === "vi" ? "Xem lý do" : "Why"}
                          </summary>
                          <ul className="mt-1 list-disc space-y-1 pl-4">
                            {result.insights.map((insight, index) => (
                              <li key={`${result.id}-${index}`}>{insight}</li>
                            ))}
                          </ul>
                        </details>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>

        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            onClick={() => onOpenChange(false)}
          >
            {language === "vi" ? "Đóng" : "Close"}
          </Button>
          <Button
            type="button"
            onClick={() => void analyzeRooms()}
            disabled={loading || roomsLoading || selectedRoomIds.length === 0}
          >
            <Sparkles className="h-4 w-4" />
            {loading
              ? language === "vi"
                ? "Đang phân tích..."
                : "Analyzing..."
              : language === "vi"
                ? `Phân tích ${selectedRoomIds.length} phòng`
                : `Analyze ${selectedRoomIds.length} rooms`}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
