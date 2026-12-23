"use client";

import MainLayout from "@/components/main-layout";
import DashboardManagementLayout from "@/module/QuanLyDashboard/components/dashboard-management-layout";
import { useAuthGuard } from "@/hook/useAuthGuard";
import PageLoader from "@/components/page-loader";

export default function Home() {
  const { isAuthenticated, isLoading } = useAuthGuard();

  // Show loading during hydration
  if (isLoading) {
    return <PageLoader />;
  }

  // Đang chuyển hướng tới trang đăng nhập
  if (!isAuthenticated) {
    return <PageLoader />;
  }

  return (
    <MainLayout>
      <div>
        <DashboardManagementLayout />
      </div>
    </MainLayout>
  );
}
