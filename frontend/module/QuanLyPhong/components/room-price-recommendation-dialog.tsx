"use client";

import { useCallback, useEffect, useState } from "react";
import { AlertCircle, RefreshCw, Sparkles } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useConfirm } from "@/components/confirm-dialog";
import { useLanguageStore } from "@/zustand/language-tranlator";
import { useCan } from "@/zustand/permission-store";
import {
  PriceChangeHistory,
  roomPricingApi,
  RoomPriceRecommendation,
} from "../api/room-pricing-api";
import { Room } from "../types/room-types";

interface RoomPriceRecommendationDialogProps {
  room: Room;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onApplied: () => void;
}

const money = (value: number | null) =>
  value === null ? "—" : `${new Intl.NumberFormat("vi-VN").format(value)} ₫`;

const recommendationLabel = (
  recommendation: RoomPriceRecommendation["recommendation"],
  language: string,
) => {
  const labels = {
    INCREASE: language === "vi" ? "Đề xuất tăng giá" : "Consider an increase",
    HOLD: language === "vi" ? "Giữ nguyên giá" : "Keep current price",
    DECREASE: language === "vi" ? "Đề xuất giảm giá" : "Consider a decrease",
    INSUFFICIENT_DATA:
      language === "vi" ? "Chưa đủ dữ liệu" : "Insufficient data",
  };
  return labels[recommendation];
};

export function RoomPriceRecommendationDialog({
  room,
  open,
  onOpenChange,
  onApplied,
}: RoomPriceRecommendationDialogProps) {
  const { language } = useLanguageStore();
  const { confirm, ConfirmDialog } = useConfirm();
  const [recommendation, setRecommendation] =
    useState<RoomPriceRecommendation | null>(null);
  const [history, setHistory] = useState<RoomPriceRecommendation[]>([]);
  const [priceChanges, setPriceChanges] = useState<PriceChangeHistory[]>([]);
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState(false);
  const [applied, setApplied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const canReadPricing = useCan("pricing.read");
  const canApplyPricing = useCan("pricing.apply");

  const loadRecommendation = useCallback(async () => {
    setLoading(true);
    setError(null);
    setApplied(false);
    try {
      const latest = await roomPricingApi.analyze(room.room_id);
      setRecommendation(latest);
      // Lịch sử phân tích / đổi giá cần pricing.read.
      if (!canReadPricing) return;
      const [records, changes] = await Promise.all([
        roomPricingApi.history(room.room_id),
        roomPricingApi.priceChanges(room.room_id),
      ]);
      setHistory(records);
      setPriceChanges(changes);
    } catch (requestError) {
      setError(
        requestError instanceof Error
          ? requestError.message
          : language === "vi"
            ? "Không thể tải phân tích giá."
            : "Unable to load price analysis.",
      );
    } finally {
      setLoading(false);
    }
  }, [language, room.room_id, canReadPricing]);

  useEffect(() => {
    if (open) void loadRecommendation();
  }, [loadRecommendation, open]);

  const applyRecommendation = async () => {
    if (!canApplyPricing || !recommendation?.canApply || applying) return;
    const accepted = await confirm({
      title: language === "vi" ? "Xác nhận áp dụng giá" : "Confirm price update",
      message:
        language === "vi"
          ? `Cập nhật giá cơ bản phòng "${room.name}" thành ${money(recommendation.recommendedPrice)}? Thao tác này chỉ áp dụng cho hợp đồng mới; hợp đồng và hóa đơn hiện tại không thay đổi.`
          : `Set the base rent for "${room.name}" to ${money(recommendation.recommendedPrice)}? This only affects new contracts; existing contracts and invoices will not change.`,
      confirmText: language === "vi" ? "Áp dụng giá" : "Apply price",
    });
    if (!accepted) return;

    setApplying(true);
    setError(null);
    try {
      await roomPricingApi.apply(recommendation.id);
      setApplied(true);
      onApplied();
      if (!canReadPricing) return;
      try {
        const [records, changes] = await Promise.all([
          roomPricingApi.history(room.room_id),
          roomPricingApi.priceChanges(room.room_id),
        ]);
        setHistory(records);
        setPriceChanges(changes);
      } catch (historyError) {
        setError(
          historyError instanceof Error
            ? historyError.message
            : language === "vi"
              ? "Đã áp dụng giá nhưng không tải lại được lịch sử."
              : "Price applied, but history could not be refreshed.",
        );
      }
    } catch (requestError) {
      setError(
        requestError instanceof Error
          ? requestError.message
          : language === "vi"
            ? "Không thể áp dụng giá đề xuất."
            : "Unable to apply the recommended price.",
      );
    } finally {
      setApplying(false);
    }
  };

  const confidenceLabel = recommendation
    ? {
        LOW: language === "vi" ? "Thấp" : "Low",
        MEDIUM: language === "vi" ? "Trung bình" : "Medium",
        HIGH: language === "vi" ? "Cao" : "High",
        INSUFFICIENT: language === "vi" ? "Chưa đủ mẫu" : "Insufficient",
      }[recommendation.confidence]
    : "";

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <Sparkles className="h-5 w-5 text-indigo-600" />
              {language === "vi" ? "Đề xuất giá phòng" : "Room price recommendation"} — {room.name}
            </DialogTitle>
            <DialogDescription>
              {language === "vi"
                ? "Thống kê giá thuê thực tế trong dữ liệu của chính chủ trọ; đây không phải mô hình ML hoặc báo giá thị trường."
                : "Statistics from this manager’s recorded rents; not an ML model or an external market quote."}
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

            {loading && (
              <div className="py-8 text-center text-sm text-gray-600">
                {language === "vi" ? "Đang phân tích dữ liệu..." : "Analyzing rent data..."}
              </div>
            )}

            {!loading && recommendation && (
              <>
                <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                  <Metric
                    label={language === "vi" ? "Giá hiện tại" : "Current price"}
                    value={money(recommendation.currentPrice)}
                  />
                  <Metric
                    label={language === "vi" ? "Giá tham chiếu nội bộ" : "Internal reference"}
                    value={money(recommendation.referencePrice)}
                  />
                  <Metric
                    label={language === "vi" ? "Giá đề xuất" : "Suggested price"}
                    value={money(recommendation.recommendedPrice)}
                  />
                  <Metric
                    label={language === "vi" ? "Lệch so với tham chiếu" : "Vs. reference"}
                    value={
                      recommendation.differencePercent === null
                        ? "—"
                        : `${recommendation.differencePercent > 0 ? "+" : ""}${recommendation.differencePercent}%`
                    }
                  />
                </div>

                <div className="rounded-lg border border-indigo-100 bg-indigo-50/70 p-4">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-semibold text-indigo-950">
                      {recommendationLabel(recommendation.recommendation, language)}
                    </span>
                    <span className="text-sm text-indigo-800">
                      {language === "vi" ? "Độ tin cậy theo số mẫu" : "Sample-count confidence"}: {confidenceLabel}
                    </span>
                  </div>
                  <p className="mt-1 text-sm text-indigo-900">
                    {language === "vi" ? "Khoảng giá tham khảo" : "Reference range"}:{" "}
                    {money(recommendation.rangeMin)} – {money(recommendation.rangeMax)}
                  </p>
                  <p className="mt-1 text-sm text-indigo-900">
                    {language === "vi" ? "Số phòng so sánh" : "Comparable rooms"}:{" "}
                    {recommendation.comparableCount} / {recommendation.minimumComparables}
                  </p>
                  <p className="mt-1 text-xs text-indigo-800">
                    {language === "vi" ? "Thời điểm" : "Analyzed"}:{" "}
                    {new Date(recommendation.generatedAt).toLocaleString()} ·{" "}
                    {recommendation.modelVersion}
                  </p>
                </div>

                <section>
                  <h3 className="mb-2 font-semibold">
                    {language === "vi" ? "Giải thích" : "Why this result"}
                  </h3>
                  <ul className="list-disc space-y-1 pl-5 text-sm text-gray-700">
                    {recommendation.insights.map((insight, index) => (
                      <li key={`${index}-${insight}`}>{insight}</li>
                    ))}
                  </ul>
                </section>

                {history.length > 1 && (
                  <section>
                    <h3 className="mb-2 font-semibold">
                      {language === "vi" ? "Lịch sử phân tích gần đây" : "Recent analysis history"}
                    </h3>
                    <div className="max-h-36 space-y-2 overflow-y-auto text-sm">
                      {history.slice(1).map((item) => (
                        <div
                          key={item.id}
                          className="flex flex-wrap justify-between gap-x-3 rounded-md bg-gray-50 px-3 py-2"
                        >
                          <span>{new Date(item.generatedAt).toLocaleString()}</span>
                          <span>
                            {money(item.recommendedPrice)} · {item.comparableCount}{" "}
                            {language === "vi" ? "mẫu" : "samples"}
                          </span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}

                {priceChanges.length > 0 && (
                  <section>
                    <h3 className="mb-2 font-semibold">
                      {language === "vi" ? "Lịch sử thay đổi giá cơ bản" : "Base-rent change history"}
                    </h3>
                    <div className="max-h-36 space-y-2 overflow-y-auto text-sm">
                      {priceChanges.map((change) => (
                        <div
                          key={change.id}
                          className="flex flex-wrap justify-between gap-x-3 rounded-md bg-gray-50 px-3 py-2"
                        >
                          <span>{new Date(change.thoiGian).toLocaleString()}</span>
                          <span>
                            {money(change.giaCu)} → {money(change.giaMoi)}
                          </span>
                          <span className="w-full text-xs text-gray-500">
                            {change.lyDo}
                          </span>
                        </div>
                      ))}
                    </div>
                  </section>
                )}
              </>
            )}
          </div>

          <DialogFooter className="gap-2">
            <Button
              type="button"
              variant="outline"
              onClick={() => void loadRecommendation()}
              disabled={loading || applying}
            >
              <RefreshCw className="h-4 w-4" />
              {language === "vi" ? "Phân tích lại" : "Analyze again"}
            </Button>
            {canApplyPricing && recommendation?.canApply && (
              <Button
                type="button"
                onClick={() => void applyRecommendation()}
                disabled={loading || applying || applied}
              >
                {applying
                  ? language === "vi"
                    ? "Đang áp dụng..."
                    : "Applying..."
                  : applied
                    ? language === "vi"
                      ? "Đã áp dụng"
                      : "Applied"
                    : language === "vi"
                      ? "Áp dụng giá đề xuất"
                      : "Apply suggested price"}
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <ConfirmDialog />
    </>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg border bg-white p-3">
      <p className="text-xs text-gray-500">{label}</p>
      <p className="mt-1 break-words font-semibold text-gray-900">{value}</p>
    </div>
  );
}
