// 编写一个函数生成一个随机颜色，格式为#xxxxxx
export const generateRandomColor = () => {
  return `#${Math.floor(Math.random() * 16777215).toString(16)}`;
};
