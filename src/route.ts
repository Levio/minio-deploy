import { lazy } from "react";

const routes = [
  {
    path: "/root/environments",
    name: "minio环境",
    component: lazy(() => import("@/views/environments")),
  },
  {
    path: "/root/environments/config",
    name: "minio环境配置",
    component: lazy(() => import("@/views/environments/config")),
  },
  {
    path: "/root/minio",
    name: "minio功能包",
    component: lazy(() => import("@/views/minio")),
  },
  {
    path: "/root/minio/config",
    name: "minio环境Config配置",
    component: lazy(() => import("@/views/minioConfig")),
  },
];

export default routes;
